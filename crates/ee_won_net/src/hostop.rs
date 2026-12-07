//! The Rust op base (round 9): an op whose members and every step are Rust's, over the C++ objects it drives (its
//! sockets, the socket ops, timers, child ops, the file it reads), through ONE narrow C interface. The C++ side is
//! one class, `RustServerOp` (a `ServerOp`, WONRouting.h): its virtual `RunHook`, `CleanupHook` and `CallbackHook`
//! and the completions of the timers and repeating receives it made come here ([`ee_won_hostop_run`],
//! [`ee_won_hostop_cleanup`], [`ee_won_hostop_callback`]), and everything the op does to a C++ object is one
//! [`EeWonHostCall`] through one function the class binds ([`ee_won_hostop_bind`]). So an op ported here has no
//! C++ class, no hook table and no shim of its own: `MultiPingOp` (multiping.rs), `FilePushOp` (filepush.rs) and
//! `FTPGetOp` (ftpop.rs) are the first.
//!
//! The calls are primitives of the original's statements (`new RecvBytesFromOp(n)`, `socket->QueueOp(op, t)`,
//! `Track(op, id)`, `op->RunAsync(t)`, `Finish(status)`, `TimeLeft()`, a blocking `SendBytesTo`, ...), made in the
//! original's order, so a driver logging them over stand-ins compares the Rust op with the original's statements
//! call for call (`tests/won/won_hostop_test.cpp`, golden `golden_hostop.txt`).
//!
//! Objects are C++ `RefCount*`. A call that makes one returns it with a reference the op owns, released with
//! [`Host::release`]. A call can re-enter the op (a queued op completing at once, `Finish` delivering, a socket's
//! close killing its ops): the op's state is behind a mutex taken only for statements that make no call, never
//! across one (tests assert it), so re-entry and the socket threads' completions find it free.

use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};

use crate::ffi::{self, EeWonByteSink};

/// `WS_Success`
pub(crate) const ST_SUCCESS: i32 = 0;
/// `WS_Pending`
pub(crate) const ST_PENDING: i32 = 100000;
/// `OP_MODE_ASYNC`
pub(crate) const MODE_ASYNC: i32 = 1;
/// An infinite wait (`(DWORD)-1`)
pub(crate) const FOREVER: u32 = 0xffff_ffff;

// The calls (`EeWonHostCall::code`). Queries of the op itself:
/// `GetStatus()` -> out_num
pub const EE_WON_HOST_STATUS: i32 = 1;
/// `GetMode()` -> out_num
pub const EE_WON_HOST_MODE: i32 = 2;
/// `TimeLeft()` -> out_num
pub const EE_WON_HOST_TIME_LEFT: i32 = 3;
/// `WONTickCount()` -> out_num
pub const EE_WON_HOST_TICK: i32 = 4;
/// `rand()` -> out_num
pub const EE_WON_HOST_RAND: i32 = 5;
/// `srand(time(NULL))`
pub const EE_WON_HOST_SRAND: i32 = 6;
/// `ServerOp::mLengthFieldSize` -> out_num
pub const EE_WON_HOST_LFS: i32 = 7;
/// `ServerOp::SendTime()` -> out_num
pub const EE_WON_HOST_SEND_TIME: i32 = 8;
/// `ServerOp::RecvTime()` -> out_num
pub const EE_WON_HOST_RECV_TIME: i32 = 9;
// New objects (one reference the op owns):
/// `new BlockingSocket(num0)` (0 TCP, 1 UDP) -> out_obj
pub const EE_WON_HOST_NEW_SOCKET: i32 = 10;
/// a new socket op of kind num0 (`EE_WON_HOST_OP_*`) on socket obj0 (NULL: the queue's) with data, addr and
/// length num1 -> out_obj
pub const EE_WON_HOST_NEW_OP: i32 = 11;
/// `new AsyncOp` whose completion calls the op back with id num0 (`ee_won_hostop_callback`) -> out_obj
pub const EE_WON_HOST_NEW_TIMER: i32 = 12;
/// `new PeerAuthOp(addr, mAuthContext, mAuthType, obj0, num0)` with `CopyMaxTimes(this)` -> out_obj
pub const EE_WON_HOST_NEW_PEER_AUTH: i32 = 13;
// Reads of an object obj0:
/// `op->GetStatus()` -> out_num
pub const EE_WON_HOST_OP_STATUS: i32 = 20;
/// a receive op's bytes (`GetBytes` / `GetMsg`; none: NULL) -> the sink
pub const EE_WON_HOST_OP_BYTES: i32 = 21;
/// a datagram receive's sender (`GetAddr`) -> out_addr
pub const EE_WON_HOST_OP_ADDR: i32 = 22;
/// a socket op's socket (`GetSocket`) -> out_obj, borrowed
pub const EE_WON_HOST_OP_SOCKET: i32 = 23;
/// a peer auth op's session key (`GetSession()->GetKey()`; no session: none) -> the sink
pub const EE_WON_HOST_PEER_AUTH_KEY: i32 = 24;
/// `op->IsKilled()` (NULL: the op itself) -> out_num
pub const EE_WON_HOST_OP_KILLED: i32 = 25;
// Immediate socket calls:
/// `socket->Fn2B0D90(num0, num1)` (the bind) -> out_num
pub const EE_WON_HOST_SOCKET_BIND: i32 = 30;
/// `socket->SetLengthFieldSize(num0)`
pub const EE_WON_HOST_SOCKET_SET_LFS: i32 = 31;
/// `IPAddr::SetWithDefaultPort(data, num0)` (a name lookup) -> out_addr, out_num (valid)
pub const EE_WON_HOST_RESOLVE: i32 = 32;
/// a receive op's `SetProgressCompletion(obj1, num0)`
pub const EE_WON_HOST_RECV_PROGRESS: i32 = 33;
/// a receive op's `SetFilePath(data)`, `SetAppendFile(num0)`
pub const EE_WON_HOST_RECV_FILE: i32 = 34;
// Blocking socket calls (status -> out_num):
/// `socket->SendBytesTo(data, addr, num0)`
pub const EE_WON_HOST_SEND_BYTES_TO: i32 = 40;
/// `socket->RecvBytesFrom(bytes, num0, addr, num1)` -> the sink, out_addr
pub const EE_WON_HOST_RECV_BYTES_FROM: i32 = 41;
/// `socket->SendBytes(data, num0)`
pub const EE_WON_HOST_SEND_BYTES: i32 = 42;
/// `socket->SendMsg(data, num0)`
pub const EE_WON_HOST_SEND_MSG: i32 = 43;
/// `socket->RecvBytes(bytes, num0, num1)` -> the sink
pub const EE_WON_HOST_RECV_BYTES: i32 = 44;
/// `socket->RecvMsg(bytes, num0)` -> the sink
pub const EE_WON_HOST_RECV_MSG: i32 = 45;
/// `op->RunBlock(num0)` -> out_num (0/1)
pub const EE_WON_HOST_RUN_BLOCK: i32 = 46;
/// `socket->Connect(addr, num0)`
pub const EE_WON_HOST_CONNECT: i32 = 47;
// The op's file (one per op):
/// `mFile.Attach(PlatFOpen(data, "rb"))` -> out_num (0: none)
pub const EE_WON_HOST_FILE_OPEN: i32 = 50;
/// `fread(buffer, 1, num0, file)` -> the sink
pub const EE_WON_HOST_FILE_READ: i32 = 51;
/// `mFile.Detach()`
pub const EE_WON_HOST_FILE_CLOSE: i32 = 52;
/// `stat(data)`'s size -> out_num (-1: no file)
pub const EE_WON_HOST_FILE_SIZE: i32 = 53;
// Calls that may call back into the op:
/// `Finish(num0)`
pub const EE_WON_HOST_FINISH: i32 = 60;
/// `obj0->Kill(num0)` (NULL: the op itself)
pub const EE_WON_HOST_KILL: i32 = 61;
/// `Track(obj0, num0)`
pub const EE_WON_HOST_TRACK: i32 = 62;
/// `obj0->QueueOp(obj1, num0)` (the socket, the op)
pub const EE_WON_HOST_QUEUE: i32 = 63;
/// `obj0->RunAsync(num0)`
pub const EE_WON_HOST_RUN_ASYNC: i32 = 64;
/// `obj0->Close()` (a socket)
pub const EE_WON_HOST_CLOSE: i32 = 65;
/// `obj0->SetRepeatCompletion(...)` calling the op back with id num0, then `obj0->SetRepeatOp(obj1)`
pub const EE_WON_HOST_SET_REPEAT: i32 = 66;
/// `obj0->Complete(this)` (a completion)
pub const EE_WON_HOST_COMPLETE: i32 = 67;
/// `AsyncOpWithTracker::CleanupHook()`
pub const EE_WON_HOST_BASE_CLEANUP: i32 = 68;
/// `obj0->Release()`
pub const EE_WON_HOST_RELEASE: i32 = 69;
/// `obj0->AddRef()`
pub const EE_WON_HOST_ADD_REF: i32 = 70;
// The request exchange (reqhost.rs: `ServerRequestOp`'s statements):
/// `mAuthType` -> out_num
pub const EE_WON_HOST_AUTH_TYPE: i32 = 80;
/// `mAuthContext != NULL` -> out_num
pub const EE_WON_HOST_HAS_AUTH: i32 = 81;
/// `ServerOp::ConnectTime()` -> out_num
pub const EE_WON_HOST_CONNECT_TIME: i32 = 82;
/// `GetTimeout()` -> out_num
pub const EE_WON_HOST_TIMEOUT: i32 = 83;
/// `mAuthContext->GetPeerData()->GetCertificate()->GetUserId()` -> out_num
pub const EE_WON_HOST_CERT_USER_ID: i32 = 84;
/// a server context obj0's `CopyAddresses(list)` -> the sink (six bytes each)
pub const EE_WON_HOST_CTX_ADDRS: i32 = 85;
/// a server context obj0's `NotifyFailed(addr)`
pub const EE_WON_HOST_CTX_FAILED: i32 = 86;
/// `mAuthContext->GetSession(addr)` -> out_obj (a reference; none: NULL)
pub const EE_WON_HOST_GET_SESSION: i32 = 87;
/// `mAuthContext->PutSession(addr, obj0)`
pub const EE_WON_HOST_PUT_SESSION: i32 = 88;
/// a socket obj0's `AddMsgTransform(new CryptTransform(obj1))` (a session handle the transform holds)
pub const EE_WON_HOST_ADD_CRYPT: i32 = 89;
/// `mTracker.KillAll()` (may call back)
pub const EE_WON_HOST_KILL_ALL: i32 = 90;
/// a peer auth op's `GetSession()` -> out_obj (a reference; none: NULL)
pub const EE_WON_HOST_PEER_AUTH_SESSION: i32 = 91;
/// a peer auth op's `GetGetCertStatus()` -> out_num
pub const EE_WON_HOST_PEER_AUTH_CERT: i32 = 92;
/// `dynamic_cast<RecvMsgOp*>(obj0) != NULL` -> out_num
pub const EE_WON_HOST_OP_IS_RECV_MSG: i32 = 93;
// DetectFirewallOp's (fwhost.rs):
/// a socket obj0's `Listen(1000)` -> out_num
pub const EE_WON_HOST_SOCKET_LISTEN: i32 = 94;
/// a socket obj0's `GetLocalPort()` -> out_num
pub const EE_WON_HOST_SOCKET_PORT: i32 = 95;
/// an op obj0's `Run(num0, num1)` (mode, timeout) -> out_num (the status)
pub const EE_WON_HOST_RUN: i32 = 96;
// GetCertOp's (certhost.rs: round 6's hooks; ctx an auth context, kind 1 `AuthCertificate`, 2 `Auth2Certificate`):
/// `AuthContext::GetVerifierKey().IsPublic()` -> out_num
pub const EE_WON_HOST_CERT_VERIFIER_PUBLIC: i32 = 100;
/// ctx obj0's `GetPeerData()` -> out_obj (a reference)
pub const EE_WON_HOST_CERT_CTX_PEER: i32 = 101;
/// peer obj0's `GetPubKeyBlock()` -> out_obj (borrowed)
pub const EE_WON_HOST_CERT_PEER_BLOCK: i32 = 102;
/// peer obj0's `GetAuthDelta()` -> out_num
pub const EE_WON_HOST_CERT_PEER_DELTA: i32 = 103;
/// ctx obj0's `LoadSecretList()`
pub const EE_WON_HOST_CERT_LOAD_SECRETS: i32 = 104;
/// block obj0's `IsValid()` -> out_num
pub const EE_WON_HOST_CERT_BLOCK_VALID: i32 = 105;
/// ctx obj0's `SetPeerData(new AuthPeerData(obj1))` (a block)
pub const EE_WON_HOST_CERT_SET_PEER_FROM_BLOCK: i32 = 106;
/// block obj0's `GetId()` -> out_num
pub const EE_WON_HOST_CERT_BLOCK_ID: i32 = 107;
/// block obj0's `GetCurrentKey().Encrypt(data)` -> the sink (NULL: not called)
pub const EE_WON_HOST_CERT_BLOCK_ENCRYPT: i32 = 108;
/// ctx obj0's `GetUserName()` (UTF-16 LE) -> the sink
pub const EE_WON_HOST_CERT_USER: i32 = 109;
/// ctx obj0's `GetPassword()` (UTF-16 LE) -> the sink
pub const EE_WON_HOST_CERT_PASSWORD: i32 = 110;
/// what ctx obj0's `AppendCommunityData` appends -> the sink
pub const EE_WON_HOST_CERT_COMMUNITY: i32 = 111;
/// what ctx obj0's `AppendHashes(data)` appends -> the sink
pub const EE_WON_HOST_CERT_HASHES: i32 = 112;
/// ctx obj0's `AddSecret(data)`
pub const EE_WON_HOST_CERT_ADD_SECRET: i32 = 113;
/// ctx obj0's `RemoveSecret(data)`
pub const EE_WON_HOST_CERT_REMOVE_SECRET: i32 = 114;
/// `new AuthCertificate(data)` (num0 1) or `new Auth2Certificate(data)` -> out_obj
pub const EE_WON_HOST_CERT_NEW: i32 = 115;
/// certificate obj0 (kind num0)'s `IsValid()` -> out_num
pub const EE_WON_HOST_CERT_VALID: i32 = 116;
/// block obj0's `Verify(obj1)` (a certificate of kind num0) -> out_num
pub const EE_WON_HOST_CERT_BLOCK_VERIFY: i32 = 117;
/// certificate obj0 (kind num0)'s `ComputeAuthDelta()` -> out_num
pub const EE_WON_HOST_CERT_DELTA: i32 = 118;
/// certificate obj0 (kind num0)'s issue and expire times -> the sink (two 64-bit LE numbers)
pub const EE_WON_HOST_CERT_TIMES: i32 = 119;
/// `new AuthPubKeyBlock(data)` -> out_obj
pub const EE_WON_HOST_CERT_NEW_BLOCK: i32 = 120;
/// block obj0's `IsValidAndVerified(AuthContext::GetVerifierKey())` -> out_num
pub const EE_WON_HOST_CERT_BLOCK_VERIFIED: i32 = 121;
/// ctx obj0's `CommitSecrets(num0, num1)`
pub const EE_WON_HOST_CERT_COMMIT: i32 = 122;
/// a new private key (`ElGamal`, not a `RefCount`) -> out_obj
pub const EE_WON_HOST_CERT_PRIV_NEW: i32 = 123;
/// private key obj0's `SetPrivateKey(data)` -> out_num
pub const EE_WON_HOST_CERT_PRIV_SET: i32 = 124;
/// `delete` private key obj0
pub const EE_WON_HOST_CERT_PRIV_FREE: i32 = 125;
/// `new AuthPeerData(obj0, obj1, *key num0, num1, obj2)` (certificate, block, the private key, the delta, the
/// second certificate) -> out_obj
pub const EE_WON_HOST_CERT_NEW_PEER: i32 = 126;
/// ctx obj0's `SetPassword(data)` (UTF-16 LE)
pub const EE_WON_HOST_CERT_SET_PASSWORD: i32 = 127;
/// ctx obj0's `SetPeerData(obj1)`
pub const EE_WON_HOST_CERT_SET_PEER: i32 = 128;
/// ctx obj0's `ClearOneTimeData()`
pub const EE_WON_HOST_CERT_CLEAR_ONE_TIME: i32 = 129;
// HTTPGetOp's (httpget.rs):
/// a socket obj0's `IsConnected()` -> out_num
pub const EE_WON_HOST_SOCKET_CONNECTED: i32 = 130;
/// a socket obj0's `Kill()`
pub const EE_WON_HOST_SOCKET_KILL: i32 = 131;
/// a socket obj0's `GetSocketStatus()` -> out_num
pub const EE_WON_HOST_SOCKET_STATUS: i32 = 132;
/// a socket obj0's `RecvCRMsg(line, num0)` -> out_num (the status), the line (none: NULL)
pub const EE_WON_HOST_RECV_CR: i32 = 133;
/// `WONFile(data)`'s `Exists()` (num0 0), `GetSize()` (1), `GetModifyTime()` (2) -> out_num
pub const EE_WON_HOST_FILE_STAT: i32 = 134;
/// `time(NULL)` -> out_num
pub const EE_WON_HOST_TIME: i32 = 135;
/// a cache obj0's `GetEntry(data)` -> out_obj (a reference taken; none: NULL)
pub const EE_WON_HOST_CACHE_ENTRY: i32 = 136;
/// a cache entry obj0's `IsValid()` (num0 0), `GetExpirationTime()` (1) -> out_num; `GetLocalPath()` (2),
/// `GetEntityTag()` (3) -> the bytes
pub const EE_WON_HOST_ENTRY_GET: i32 = 137;
/// a cache entry obj0's `SetValid(num1)` (num0 0), `SetExpirationTime(num1)` (1), `SetEntityTag(data)` (3)
pub const EE_WON_HOST_ENTRY_SET: i32 = 138;
/// a cache obj0's `UpdateEntry(obj1)`
pub const EE_WON_HOST_CACHE_UPDATE: i32 = 139;
/// a receive op obj0's `SetSkipBytes(true)`
pub const EE_WON_HOST_RECV_SKIP: i32 = 140;
/// a receive op obj0's `SetBinaryFile(num0)`
pub const EE_WON_HOST_RECV_BINARY: i32 = 141;
/// a receive op obj0's `SetFileModifyTime(num0)`
pub const EE_WON_HOST_RECV_MODIFY_TIME: i32 = 142;
/// the web proxy file's host (`HTTPGetOp::mStaticProxyHost`) -> the bytes
pub const EE_WON_HOST_HTTP_PROXY: i32 = 143;
/// `new HTTPGetOp(host, path)` (data: the host's num0 bytes, then the path) -> out_obj (a `RustServerOp`)
pub const EE_WON_HOST_NEW_HTTP_GET: i32 = 144;
/// a `RustServerOp` obj0's result num0 (element num1) -> out_num
pub const EE_WON_HOST_HOSTOP_NUM: i32 = 145;
/// a `RustServerOp` obj0's result bytes num0 (element num1) -> the bytes (none: NULL)
pub const EE_WON_HOST_HOSTOP_BYTES: i32 = 146;
/// a `RustServerOp` obj0's setter num0 (the number num1, data, the object obj1)
pub const EE_WON_HOST_HOSTOP_SET: i32 = 147;
// GetHTTPDocumentOp's (httpdoc.rs):
/// an HTTP get obj0's `GetLastModifiedTime()` (the C++ side's, over its local file) -> out_num
pub const EE_WON_HOST_HTTP_MODIFIED: i32 = 148;
/// `PlatFOpen(data, "r")` and its `fgetc` -> out_num (-2: no file, -1: EOF)
pub const EE_WON_HOST_FILE_FIRST_CHAR: i32 = 149;
/// an HTTP session obj0's `AddOp(obj1)`
pub const EE_WON_HOST_SESSION_ADD: i32 = 150;
/// the op's `mTracker.IsEmpty()` -> out_num
pub const EE_WON_HOST_TRACKER_EMPTY: i32 = 151;
// PeerAuthOp's and PeerAuthServerOp's (peerop.rs):
/// `ServerOp::mSocket` -> out_obj, borrowed
pub const EE_WON_HOST_OWN_SOCKET: i32 = 152;
/// a socket obj0's `GetLengthFieldSize()` -> out_num
pub const EE_WON_HOST_SOCKET_LFS: i32 = 153;
/// `mClientKeySize | mUseClientKey << 8` -> out_num
pub const EE_WON_HOST_CLIENT_KEY: i32 = 154;
/// `mAuthContext->GetPeerData()` -> out_num: a new `EeWonAuthObj*` reference the op takes (0: none)
pub const EE_WON_HOST_PEER_CTX_DATA: i32 = 155;
/// `mAuthContext->RefreshBlock(num0)` -> out_num (the status)
pub const EE_WON_HOST_PEER_REFRESH_BLOCK: i32 = 156;
/// `new LightGetCertOp`'s run (a plain `AsyncOp`; its member is the op's `EeWonLightCert`) -> out_obj
pub const EE_WON_HOST_PEER_NEW_LIGHT: i32 = 157;
/// `mAuthContext->RefreshAsync(obj0, num0)`: the light op's run and its member (an `EeWonLightCert*`, borrowed);
/// may call back
pub const EE_WON_HOST_PEER_REFRESH_ASYNC: i32 = 158;
/// `new AuthSession(num0)` (an `EeWonAuthSession*` the session takes) -> out_obj: answered in Rust for a bound op,
/// a session handle (hostauth.rs, round 22)
pub const EE_WON_HOST_PEER_NEW_SESSION: i32 = 160;
/// a C++ `AuthContext*` obj0 (NULL: the op's `mAuthContext`) -> out_obj: its Rust object (`AuthContext::Core()`,
/// borrowed; NULL for none). The certificate and auth context calls are answered in Rust over it (hostauth.rs).
pub const EE_WON_HOST_AUTH_CORE: i32 = 161;
/// a C++ object obj0 (NULL: the op itself) -> out_obj: its Rust object of the kind num0 (`EE_WON_HOST_CORE_*`,
/// borrowed; NULL when the object is not of that class). The socket and op calls are answered in Rust over it
/// (hostsock.rs, net round 23).
pub const EE_WON_HOST_SOCK_CORE: i32 = 162;

// `EE_WON_HOST_SOCK_CORE`'s kinds (num0):
/// an `AsyncSocket`'s `EeWonAsyncSocket`
pub const EE_WON_HOST_CORE_SOCKET: i64 = 0;
/// a `QueueSocket`'s `EeWonQueueSocket`
pub const EE_WON_HOST_CORE_QUEUE: i64 = 1;
/// an `AsyncOp`'s `EeWonAsyncOp`
pub const EE_WON_HOST_CORE_OP: i64 = 2;
/// a `SocketOp`'s `EeWonSocketOp`
pub const EE_WON_HOST_CORE_SOCKET_OP: i64 = 3;
/// a `RustServerOp`'s Rust op (`EeWonHostOp`)
pub const EE_WON_HOST_CORE_HOSTOP: i64 = 4;
/// a `ServerContext`'s server list
pub const EE_WON_HOST_CORE_CONTEXT: i64 = 5;

// Socket op kinds (`EE_WON_HOST_NEW_OP`'s num0):
/// `ConnectOp(addr)`
pub const EE_WON_HOST_OP_CONNECT: i64 = 0;
/// `SendBytesOp(data)`
pub const EE_WON_HOST_OP_SEND_BYTES: i64 = 1;
/// `SendBytesToOp(data, addr)`
pub const EE_WON_HOST_OP_SEND_BYTES_TO: i64 = 2;
/// `SendMsgOp(data)`
pub const EE_WON_HOST_OP_SEND_MSG: i64 = 3;
/// `RecvBytesOp(num1)`
pub const EE_WON_HOST_OP_RECV_BYTES: i64 = 4;
/// `RecvMsgOp()`
pub const EE_WON_HOST_OP_RECV_MSG: i64 = 5;
/// `RecvCRMsgOp()`
pub const EE_WON_HOST_OP_RECV_CR_MSG: i64 = 6;
/// `RecvBytesFromOp(num1)`
pub const EE_WON_HOST_OP_RECV_BYTES_FROM: i64 = 7;

/// One call of the op on the C++ side: the code, its inputs, its outputs. Bytes come back through `out_sink`
/// (not called: NULL).
pub struct EeWonHostCall {
    pub code: i32,
    /// the objects (a third only where a statement takes three)
    pub obj: [*mut c_void; 3],
    pub num: [i64; 2],
    pub data: *const u8,
    pub len: usize,
    /// an address's six bytes (`IPAddr::GetSixByte`)
    pub addr: [u8; 6],
    pub out_obj: *mut c_void,
    pub out_num: i64,
    pub out_addr: [u8; 6],
    pub out_sink: EeWonByteSink,
    pub out_context: *mut c_void,
}

/// The C++ side's one function: `host` is the `RustServerOp` (or a driver's stand-in).
pub type EeWonHostFn = Option<unsafe extern "C" fn(host: *mut c_void, call: *mut EeWonHostCall)>;

/// A C++ `RefCount*` (0: none). A number, so the op's state is `Send`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct HostObj(pub(crate) usize);

pub(crate) use self::HostObj as Obj;

// (no associated consts: cbindgen would export the type)
impl HostObj {
    pub(crate) const fn none() -> HostObj {
        HostObj(0)
    }
    pub(crate) fn is_none(self) -> bool {
        self.0 == 0
    }
    pub(crate) fn ptr(self) -> *mut c_void {
        self.0 as *mut c_void
    }
    pub(crate) fn of(p: *mut c_void) -> HostObj {
        HostObj(p as usize)
    }
}

/// A call's answers.
pub(crate) struct Reply {
    pub(crate) obj: Obj,
    pub(crate) num: i64,
    pub(crate) addr: [u8; 6],
    pub(crate) bytes: Option<Vec<u8>>,
}

unsafe extern "C" fn collect(context: *mut c_void, data: *const u8, length: usize) {
    // SAFETY: `context` is the `Option<Vec<u8>>` of `Host::invoke`, alive during the call; the C++ side's bytes
    let out = unsafe { &mut *(context as *mut Option<Vec<u8>>) };
    *out = Some(unsafe { ffi::bytes(data, length) }.to_vec());
}

/// An op's plan: its members and its steps, each an associated function over the [`Host`] (which holds the
/// members behind its lock).
pub(crate) trait Plan: Send + Sized + 'static {
    /// `RunHook`
    fn run(h: &Host<Self>);
    /// a tracked op finished (`CallbackHook(op, id)`), or a completion this op made was called with `op`
    fn callback(h: &Host<Self>, id: i32, op: Obj) -> bool;
    /// `CleanupHook`
    fn cleanup(h: &Host<Self>);
    /// a result by number (`which` the op's `EE_WON_*` constant, `index` an element)
    fn num(&self, _which: i32, _index: i64) -> i64 {
        0
    }
    /// a result's bytes by number
    fn bytes(&self, _which: i32, _index: i64) -> Option<Vec<u8>> {
        None
    }
    /// a setter by number (the value as a number, bytes, an address or an object)
    fn set(_h: &Host<Self>, _which: i32, _value: &SetValue) {}
    /// the `ServerOp` members the op's constructor sets (hostbase.rs): (`mLengthFieldSize`, `mMaxConnectTime`,
    /// `mMaxSendTime`, `mMaxRecvTime`)
    fn setup(&self) -> (u8, [u32; 3]) {
        (4, [60000; 3])
    }
    /// the members, one line (the drivers' and goldens' form)
    fn describe(&self) -> String;
    /// every object reference held, taken (the destructor releases them)
    fn take_objects(&mut self) -> Vec<Obj>;
    /// a result list of directory entities by number (the directory ops, reqdir.rs)
    fn entities(&self, _which: i32, _index: i64) -> Vec<crate::dir::Entity> {
        Vec::new()
    }
}

/// A setter's value.
pub(crate) struct SetValue<'a> {
    pub(crate) num: i64,
    pub(crate) data: &'a [u8],
    pub(crate) addr: [u8; 6],
    pub(crate) obj: Obj,
}

/// The op: its plan's members behind a lock, and the C++ side's function.
pub(crate) struct Host<P> {
    st: Mutex<P>,
    bind: Mutex<(EeWonHostFn, usize)>,
    /// bound by the game (`ee_won_hostop_bind_native`): the calls that need no C++ object are answered here
    /// (hostnative.rs), not sent
    is_native: std::sync::atomic::AtomicBool,
    /// the op's file (the C++ `RustServerOp::mFile` was), for its native file calls
    file: crate::hostnative::OpFile,
    /// a natively bound op's own objects and `ServerOp`'s members (hostbase.rs)
    pub(crate) native: crate::hostbase::Native,
}

impl<P: Plan> Host<P> {
    pub(crate) fn new(plan: P) -> Host<P> {
        let base = crate::hostbase::ServerBase::new(plan.setup());
        Host {
            st: Mutex::new(plan),
            bind: Mutex::new((None, 0)),
            is_native: std::sync::atomic::AtomicBool::new(false),
            file: crate::hostnative::OpFile::default(),
            native: crate::hostbase::Native { own: Mutex::default(), base: Mutex::new(Some(base)) },
        }
    }

    /// Binds the C++ side's function (`host` its first argument): the tests' stand-ins.
    #[cfg(test)]
    pub(crate) fn bind_to(&self, f: EeWonHostFn, host: *mut c_void) {
        *self.bind.lock().unwrap_or_else(|e| e.into_inner()) = (f, host as usize);
    }

    /// The members, for statements that make no call.
    pub(crate) fn st(&self) -> MutexGuard<'_, P> {
        self.st.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn invoke(&self, code: i32, obj: [Obj; 2], num: [i64; 2], data: &[u8], addr: [u8; 6]) -> Reply {
        self.call(code, [obj[0], obj[1], Obj::none()], num, data, addr)
    }

    /// One call with all its inputs (the ops' own codes).
    pub(crate) fn call(&self, code: i32, obj: [Obj; 3], num: [i64; 2], data: &[u8], addr: [u8; 6]) -> Reply {
        // a call may re-enter the op: never under its lock
        #[cfg(test)]
        assert!(self.st.try_lock().is_ok(), "a call under the op's lock (code {code})");
        if self.is_native.load(std::sync::atomic::Ordering::Relaxed) {
            if let Some(r) = self.answer_own(code, obj, num, data, addr) {
                return r;
            }
            let core = |ctx: Obj| {
                // NULL: the op's own (`mAuthContext`, hostbase.rs)
                let ctx = if ctx.is_none() { self.base().auth_context } else { ctx };
                if ctx.is_none() {
                    return None;
                }
                let r = self.send(EE_WON_HOST_AUTH_CORE, [ctx, Obj::none(), Obj::none()], [0, 0], &[], [0; 6]);
                // SAFETY: the C++ side's borrowed object (its AuthContext alive: the op or the caller holds it)
                unsafe { crate::authobj::ctx_ref(r.obj.ptr() as *const crate::authobj::EeWonAuthCtx) }
            };
            // a peer auth op's session (a handle the op holds) read through the op's number
            if code == EE_WON_HOST_PEER_AUTH_SESSION || code == EE_WON_HOST_PEER_AUTH_KEY {
                let session = if obj[0].is_none() {
                    Obj::none()
                } else {
                    let n = i64::from(crate::peerop::EE_WON_PEEROP_SESSION);
                    Obj(self.call(EE_WON_HOST_HOSTOP_NUM, [obj[0], Obj::none(), Obj::none()], [n, 0], &[], [0; 6]).num
                        as usize)
                };
                return crate::hostauth::op_session(code, session);
            }
            if let Some(r) = crate::hostauth::answer(code, obj, num, data, addr, &core) {
                return r;
            }
            if let Some(r) = crate::hostnative::answer(&self.file, code, num, data) {
                return r;
            }
            if let Some(r) = crate::httpcache::answer(code, obj, num, data) {
                return r;
            }
            // (a blocking call's release of its C++ op answered here too)
            let send = |c: i32, o: [Obj; 3], n: [i64; 2], d: &[u8], a: [u8; 6]| {
                self.answer_refs(c, o).unwrap_or_else(|| self.send(c, o, n, d, a))
            };
            if let Some(r) = crate::hostsock::answer(code, obj, num, data, addr, &send) {
                return r;
            }
            // the C++ objects' references (after the Rust handles': certificates, sessions, cache entries)
            if let Some(r) = self.answer_refs(code, obj) {
                return r;
            }
        }
        self.send(code, obj, num, data, addr)
    }

    /// One call sent to the C++ side.
    /// One call to the bound function, never answered here.
    pub(crate) fn send_raw(&self, code: i32, obj: [Obj; 3], num: [i64; 2], data: &[u8], addr: [u8; 6]) -> Reply {
        self.send(code, obj, num, data, addr)
    }

    fn send(&self, code: i32, obj: [Obj; 3], num: [i64; 2], data: &[u8], addr: [u8; 6]) -> Reply {
        let (f, host) = *self.bind.lock().unwrap_or_else(|e| e.into_inner());
        // the game's ops have no C++ function: the C++ objects' calls are the core table's (hostcore.rs)
        if f.is_none() && self.is_native.load(std::sync::atomic::Ordering::Relaxed) {
            if let Some(r) = self.answer_cpp(code, obj, num, data, addr) {
                return r;
            }
        }
        let mut out: Option<Vec<u8>> = None;
        let mut c = EeWonHostCall {
            code,
            obj: [obj[0].ptr(), obj[1].ptr(), obj[2].ptr()],
            num,
            data: if data.is_empty() { std::ptr::null() } else { data.as_ptr() },
            len: data.len(),
            addr,
            out_obj: std::ptr::null_mut(),
            out_num: 0,
            out_addr: [0; 6],
            out_sink: collect,
            out_context: &mut out as *mut Option<Vec<u8>> as *mut c_void,
        };
        if let Some(f) = f {
            // SAFETY: the bound function's contract: it answers the call during it
            unsafe { f(host as *mut c_void, &mut c) };
        }
        Reply { obj: Obj::of(c.out_obj), num: c.out_num, addr: c.out_addr, bytes: out }
    }

    fn num_of(&self, code: i32, obj: Obj, num: [i64; 2]) -> i64 {
        self.invoke(code, [obj, Obj::none()], num, &[], [0; 6]).num
    }

    // ---- the op itself
    pub(crate) fn status(&self) -> i32 {
        self.num_of(EE_WON_HOST_STATUS, Obj::none(), [0, 0]) as i32
    }
    pub(crate) fn is_async(&self) -> bool {
        self.num_of(EE_WON_HOST_MODE, Obj::none(), [0, 0]) as i32 == MODE_ASYNC
    }
    pub(crate) fn time_left(&self) -> u32 {
        self.num_of(EE_WON_HOST_TIME_LEFT, Obj::none(), [0, 0]) as u32
    }
    pub(crate) fn tick(&self) -> u32 {
        self.num_of(EE_WON_HOST_TICK, Obj::none(), [0, 0]) as u32
    }
    pub(crate) fn rand(&self) -> i32 {
        self.num_of(EE_WON_HOST_RAND, Obj::none(), [0, 0]) as i32
    }
    pub(crate) fn srand(&self) {
        self.num_of(EE_WON_HOST_SRAND, Obj::none(), [0, 0]);
    }
    pub(crate) fn lfs(&self) -> u8 {
        self.num_of(EE_WON_HOST_LFS, Obj::none(), [0, 0]) as u8
    }
    pub(crate) fn send_time(&self) -> u32 {
        self.num_of(EE_WON_HOST_SEND_TIME, Obj::none(), [0, 0]) as u32
    }
    pub(crate) fn recv_time(&self) -> u32 {
        self.num_of(EE_WON_HOST_RECV_TIME, Obj::none(), [0, 0]) as u32
    }
    pub(crate) fn finish(&self, status: i32) {
        self.num_of(EE_WON_HOST_FINISH, Obj::none(), [i64::from(status), 0]);
    }
    pub(crate) fn base_cleanup(&self) {
        self.num_of(EE_WON_HOST_BASE_CLEANUP, Obj::none(), [0, 0]);
    }

    // ---- objects
    pub(crate) fn new_socket(&self, udp: bool) -> Obj {
        self.invoke(EE_WON_HOST_NEW_SOCKET, [Obj::none(); 2], [i64::from(udp), 0], &[], [0; 6]).obj
    }
    pub(crate) fn new_op(&self, kind: i64, socket: Obj, data: &[u8], addr: [u8; 6], length: u32) -> Obj {
        self.invoke(EE_WON_HOST_NEW_OP, [socket, Obj::none()], [kind, i64::from(length)], data, addr).obj
    }
    pub(crate) fn new_timer(&self, id: i32) -> Obj {
        self.invoke(EE_WON_HOST_NEW_TIMER, [Obj::none(); 2], [i64::from(id), 0], &[], [0; 6]).obj
    }
    pub(crate) fn new_peer_auth(&self, addr: [u8; 6], socket: Obj, use_auth2: bool) -> Obj {
        self.invoke(EE_WON_HOST_NEW_PEER_AUTH, [socket, Obj::none()], [i64::from(use_auth2), 0], &[], addr).obj
    }
    pub(crate) fn release(&self, o: Obj) {
        if !o.is_none() {
            self.num_of(EE_WON_HOST_RELEASE, o, [0, 0]);
        }
    }
    pub(crate) fn add_ref(&self, o: Obj) {
        if !o.is_none() {
            self.num_of(EE_WON_HOST_ADD_REF, o, [0, 0]);
        }
    }

    // ---- reads of an object
    pub(crate) fn op_status(&self, op: Obj) -> i32 {
        self.num_of(EE_WON_HOST_OP_STATUS, op, [0, 0]) as i32
    }
    pub(crate) fn op_bytes(&self, op: Obj) -> Option<Vec<u8>> {
        self.invoke(EE_WON_HOST_OP_BYTES, [op, Obj::none()], [0, 0], &[], [0; 6]).bytes
    }
    pub(crate) fn op_addr(&self, op: Obj) -> [u8; 6] {
        self.invoke(EE_WON_HOST_OP_ADDR, [op, Obj::none()], [0, 0], &[], [0; 6]).addr
    }
    pub(crate) fn op_socket(&self, op: Obj) -> Obj {
        self.invoke(EE_WON_HOST_OP_SOCKET, [op, Obj::none()], [0, 0], &[], [0; 6]).obj
    }
    pub(crate) fn op_killed(&self, op: Obj) -> bool {
        self.num_of(EE_WON_HOST_OP_KILLED, op, [0, 0]) != 0
    }
    pub(crate) fn resolve(&self, host: &[u8], default_port: u16) -> [u8; 6] {
        self.invoke(EE_WON_HOST_RESOLVE, [Obj::none(); 2], [i64::from(default_port), 0], host, [0; 6]).addr
    }
    pub(crate) fn connect(&self, socket: Obj, addr: [u8; 6], timeout: u32) -> i32 {
        self.invoke(EE_WON_HOST_CONNECT, [socket, Obj::none()], [i64::from(timeout), 0], &[], addr).num as i32
    }
    pub(crate) fn recv_progress(&self, op: Obj, completion: Obj, interval: u32) {
        self.invoke(EE_WON_HOST_RECV_PROGRESS, [op, completion], [i64::from(interval), 0], &[], [0; 6]);
    }
    pub(crate) fn recv_file(&self, op: Obj, path: &[u8], append: bool) {
        self.invoke(EE_WON_HOST_RECV_FILE, [op, Obj::none()], [i64::from(append), 0], path, [0; 6]);
    }
    pub(crate) fn file_size(&self, path: &[u8]) -> i64 {
        self.invoke(EE_WON_HOST_FILE_SIZE, [Obj::none(); 2], [0, 0], path, [0; 6]).num
    }
    pub(crate) fn peer_auth_key(&self, op: Obj) -> Option<Vec<u8>> {
        self.invoke(EE_WON_HOST_PEER_AUTH_KEY, [op, Obj::none()], [0, 0], &[], [0; 6]).bytes
    }

    // ---- sockets
    pub(crate) fn bind(&self, socket: Obj, port: u16, reuse: bool) -> i32 {
        self.num_of(EE_WON_HOST_SOCKET_BIND, socket, [i64::from(port), i64::from(reuse)]) as i32
    }
    pub(crate) fn set_lfs(&self, socket: Obj, size: u8) {
        self.num_of(EE_WON_HOST_SOCKET_SET_LFS, socket, [i64::from(size), 0]);
    }
    pub(crate) fn send_bytes_to(&self, socket: Obj, data: &[u8], addr: [u8; 6], timeout: u32) -> i32 {
        self.invoke(EE_WON_HOST_SEND_BYTES_TO, [socket, Obj::none()], [i64::from(timeout), 0], data, addr).num as i32
    }
    pub(crate) fn recv_bytes_from(&self, socket: Obj, size: u16, timeout: u32) -> (i32, Option<Vec<u8>>, [u8; 6]) {
        let r = self.invoke(
            EE_WON_HOST_RECV_BYTES_FROM,
            [socket, Obj::none()],
            [i64::from(size), i64::from(timeout)],
            &[],
            [0; 6],
        );
        (r.num as i32, r.bytes, r.addr)
    }
    pub(crate) fn send_bytes(&self, socket: Obj, data: &[u8], timeout: u32) -> i32 {
        self.invoke(EE_WON_HOST_SEND_BYTES, [socket, Obj::none()], [i64::from(timeout), 0], data, [0; 6]).num as i32
    }
    pub(crate) fn send_msg(&self, socket: Obj, data: &[u8], timeout: u32) -> i32 {
        self.invoke(EE_WON_HOST_SEND_MSG, [socket, Obj::none()], [i64::from(timeout), 0], data, [0; 6]).num as i32
    }
    pub(crate) fn recv_bytes(&self, socket: Obj, length: u32, timeout: u32) -> (i32, Option<Vec<u8>>) {
        let r = self.invoke(
            EE_WON_HOST_RECV_BYTES,
            [socket, Obj::none()],
            [i64::from(length), i64::from(timeout)],
            &[],
            [0; 6],
        );
        (r.num as i32, r.bytes)
    }
    pub(crate) fn recv_msg(&self, socket: Obj, timeout: u32) -> (i32, Option<Vec<u8>>) {
        let r = self.invoke(EE_WON_HOST_RECV_MSG, [socket, Obj::none()], [i64::from(timeout), 0], &[], [0; 6]);
        (r.num as i32, r.bytes)
    }
    pub(crate) fn run_block(&self, op: Obj, timeout: u32) -> bool {
        self.num_of(EE_WON_HOST_RUN_BLOCK, op, [i64::from(timeout), 0]) != 0
    }

    // ---- the file
    pub(crate) fn file_open(&self, path: &[u8]) -> bool {
        self.invoke(EE_WON_HOST_FILE_OPEN, [Obj::none(); 2], [0, 0], path, [0; 6]).num != 0
    }
    pub(crate) fn file_read(&self, length: u32) -> Vec<u8> {
        self.invoke(EE_WON_HOST_FILE_READ, [Obj::none(); 2], [i64::from(length), 0], &[], [0; 6])
            .bytes
            .unwrap_or_default()
    }
    pub(crate) fn file_close(&self) {
        self.num_of(EE_WON_HOST_FILE_CLOSE, Obj::none(), [0, 0]);
    }

    // ---- calls that may call back
    pub(crate) fn kill(&self, op: Obj, finish: bool) {
        self.num_of(EE_WON_HOST_KILL, op, [i64::from(finish), 0]);
    }
    pub(crate) fn track(&self, op: Obj, id: i32) {
        self.num_of(EE_WON_HOST_TRACK, op, [i64::from(id), 0]);
    }
    pub(crate) fn queue(&self, socket: Obj, op: Obj, timeout: u32) {
        self.invoke(EE_WON_HOST_QUEUE, [socket, op], [i64::from(timeout), 0], &[], [0; 6]);
    }
    pub(crate) fn run_async(&self, op: Obj, timeout: u32) {
        self.num_of(EE_WON_HOST_RUN_ASYNC, op, [i64::from(timeout), 0]);
    }
    pub(crate) fn close(&self, socket: Obj) {
        self.num_of(EE_WON_HOST_CLOSE, socket, [0, 0]);
    }
    pub(crate) fn set_repeat(&self, socket: Obj, op: Obj, id: i32) {
        self.invoke(EE_WON_HOST_SET_REPEAT, [socket, op], [i64::from(id), 0], &[], [0; 6]);
    }
    pub(crate) fn complete(&self, completion: Obj) {
        self.num_of(EE_WON_HOST_COMPLETE, completion, [0, 0]);
    }

    // ---- the request exchange
    pub(crate) fn auth_type(&self) -> i32 {
        self.num_of(EE_WON_HOST_AUTH_TYPE, Obj::none(), [0, 0]) as i32
    }
    pub(crate) fn has_auth(&self) -> bool {
        self.num_of(EE_WON_HOST_HAS_AUTH, Obj::none(), [0, 0]) != 0
    }
    pub(crate) fn connect_time(&self) -> u32 {
        self.num_of(EE_WON_HOST_CONNECT_TIME, Obj::none(), [0, 0]) as u32
    }
    pub(crate) fn timeout(&self) -> u32 {
        self.num_of(EE_WON_HOST_TIMEOUT, Obj::none(), [0, 0]) as u32
    }
    pub(crate) fn cert_user_id(&self) -> u32 {
        self.num_of(EE_WON_HOST_CERT_USER_ID, Obj::none(), [0, 0]) as u32
    }
    pub(crate) fn ctx_addrs(&self, context: Obj) -> Vec<[u8; 6]> {
        let b =
            self.invoke(EE_WON_HOST_CTX_ADDRS, [context, Obj::none()], [0, 0], &[], [0; 6]).bytes.unwrap_or_default();
        b.as_chunks::<6>().0.to_vec()
    }
    pub(crate) fn ctx_failed(&self, context: Obj, addr: [u8; 6]) {
        self.invoke(EE_WON_HOST_CTX_FAILED, [context, Obj::none()], [0, 0], &[], addr);
    }
    pub(crate) fn get_session(&self, addr: [u8; 6]) -> Obj {
        self.invoke(EE_WON_HOST_GET_SESSION, [Obj::none(); 2], [0, 0], &[], addr).obj
    }
    pub(crate) fn put_session(&self, addr: [u8; 6], session: Obj) {
        self.invoke(EE_WON_HOST_PUT_SESSION, [session, Obj::none()], [0, 0], &[], addr);
    }
    pub(crate) fn add_crypt(&self, socket: Obj, session: Obj) {
        self.invoke(EE_WON_HOST_ADD_CRYPT, [socket, session], [0, 0], &[], [0; 6]);
    }
    pub(crate) fn kill_all(&self) {
        self.num_of(EE_WON_HOST_KILL_ALL, Obj::none(), [0, 0]);
    }
    pub(crate) fn peer_auth_session(&self, op: Obj) -> Obj {
        self.invoke(EE_WON_HOST_PEER_AUTH_SESSION, [op, Obj::none()], [0, 0], &[], [0; 6]).obj
    }
    pub(crate) fn peer_auth_cert(&self, op: Obj) -> i32 {
        self.num_of(EE_WON_HOST_PEER_AUTH_CERT, op, [0, 0]) as i32
    }
    pub(crate) fn op_is_recv_msg(&self, op: Obj) -> bool {
        self.num_of(EE_WON_HOST_OP_IS_RECV_MSG, op, [0, 0]) != 0
    }

    // ---- the peer authentication ops
    pub(crate) fn own_socket(&self) -> Obj {
        self.invoke(EE_WON_HOST_OWN_SOCKET, [Obj::none(); 2], [0, 0], &[], [0; 6]).obj
    }
    pub(crate) fn socket_lfs(&self, socket: Obj) -> u8 {
        self.num_of(EE_WON_HOST_SOCKET_LFS, socket, [0, 0]) as u8
    }
    pub(crate) fn client_key(&self) -> i64 {
        self.num_of(EE_WON_HOST_CLIENT_KEY, Obj::none(), [0, 0])
    }
    pub(crate) fn ctx_peer_data(&self) -> Option<std::sync::Arc<crate::peerobj::PeerData>> {
        let h = self.num_of(EE_WON_HOST_PEER_CTX_DATA, Obj::none(), [0, 0]);
        // SAFETY: the answer is a new reference the op takes, or 0
        unsafe { crate::peerobj::take_peer(h as usize as *mut crate::peerobj::EeWonAuthObj) }
    }
    pub(crate) fn refresh_block(&self, timeout: u32) -> i32 {
        self.num_of(EE_WON_HOST_PEER_REFRESH_BLOCK, Obj::none(), [i64::from(timeout), 0]) as i32
    }
    pub(crate) fn new_light_get_cert(&self) -> Obj {
        self.invoke(EE_WON_HOST_PEER_NEW_LIGHT, [Obj::none(); 2], [0, 0], &[], [0; 6]).obj
    }
    pub(crate) fn refresh_async(&self, light: Obj, cert: &std::sync::Arc<crate::authflow::EeWonLightCert>) {
        let c = std::sync::Arc::as_ptr(cert) as usize as i64;
        self.num_of(EE_WON_HOST_PEER_REFRESH_ASYNC, light, [c, 0]);
    }
    pub(crate) fn new_auth_session(&self, session: *mut crate::peerauth::EeWonAuthSession) -> Obj {
        self.invoke(EE_WON_HOST_PEER_NEW_SESSION, [Obj::none(); 2], [session as usize as i64, 0], &[], [0; 6]).obj
    }

    /// `slot = o` for an object slot of the members (`o` carries the reference the slot keeps; the old one goes
    /// after, outside the lock).
    pub(crate) fn replace(&self, slot: impl FnOnce(&mut P) -> &mut Obj, o: Obj) {
        let old = std::mem::replace(slot(&mut self.st()), o);
        self.release(old);
    }
}

/// The type-erased op the C++ holds.
trait HostDyn: Send + Sync {
    fn bind(&self, f: EeWonHostFn, host: *mut c_void);
    fn set_native(&self, own: crate::hostbase::Own);
    fn base_get(&self, which: i32) -> i64;
    fn base_set(&self, which: i32, num: i64, obj: Obj);
    #[cfg(test)]
    fn call(&self, code: i32, obj: [Obj; 3], num: [i64; 2], data: &[u8], addr: [u8; 6]) -> Reply;
    fn run(&self);
    fn callback(&self, id: i32, op: Obj) -> bool;
    fn cleanup(&self);
    fn num(&self, which: i32, index: i64) -> i64;
    fn bytes(&self, which: i32, index: i64) -> Option<Vec<u8>>;
    fn set(&self, which: i32, value: &SetValue);
    fn describe(&self) -> String;
    fn release_all(&self);
    fn entities(&self, which: i32, index: i64) -> Vec<crate::dir::Entity>;
}

impl<P: Plan> HostDyn for Host<P> {
    fn bind(&self, f: EeWonHostFn, host: *mut c_void) {
        *self.bind.lock().unwrap_or_else(|e| e.into_inner()) = (f, host as usize);
    }
    fn set_native(&self, own: crate::hostbase::Own) {
        *self.native.own.lock().unwrap_or_else(|e| e.into_inner()) = own;
        self.is_native.store(true, std::sync::atomic::Ordering::Relaxed);
    }
    fn base_get(&self, which: i32) -> i64 {
        Host::base_get(self, which)
    }
    fn base_set(&self, which: i32, num: i64, obj: Obj) {
        Host::base_set(self, which, num, obj)
    }
    #[cfg(test)]
    fn call(&self, code: i32, obj: [Obj; 3], num: [i64; 2], data: &[u8], addr: [u8; 6]) -> Reply {
        Host::call(self, code, obj, num, data, addr)
    }
    fn run(&self) {
        P::run(self)
    }
    fn callback(&self, id: i32, op: Obj) -> bool {
        P::callback(self, id, op)
    }
    fn cleanup(&self) {
        P::cleanup(self)
    }
    fn num(&self, which: i32, index: i64) -> i64 {
        self.st().num(which, index)
    }
    fn bytes(&self, which: i32, index: i64) -> Option<Vec<u8>> {
        self.st().bytes(which, index)
    }
    fn set(&self, which: i32, value: &SetValue) {
        P::set(self, which, value)
    }
    fn describe(&self) -> String {
        self.st().describe()
    }
    fn entities(&self, which: i32, index: i64) -> Vec<crate::dir::Entity> {
        self.st().entities(which, index)
    }
    fn release_all(&self) {
        let objs = self.st().take_objects();
        for o in objs {
            self.release(o);
        }
        self.release_base();
    }
}

/// An op of the Rust op base, as the C++ `RustServerOp` holds it.
pub struct EeWonHostOp {
    op: Box<dyn HostDyn>,
}

impl EeWonHostOp {
    /// The op's directory listing (`GetEntities(which, index)`, R6 WON round 34's DirList).
    pub(crate) fn entities(&self, which: i32, index: i64) -> Vec<crate::dir::Entity> {
        self.op.entities(which, index)
    }
    pub(crate) fn boxed<P: Plan>(plan: P) -> *mut EeWonHostOp {
        Box::into_raw(Box::new(EeWonHostOp { op: Box::new(Host::new(plan)) }))
    }
    /// A result by number (`ee_won_hostop_num`), for the Rust readers of an op's results.
    pub(crate) fn num(&self, which: i32, index: i64) -> i64 {
        self.op.num(which, index)
    }
    /// A result's bytes by number (`ee_won_hostop_bytes`).
    pub(crate) fn bytes(&self, which: i32, index: i64) -> Option<Vec<u8>> {
        self.op.bytes(which, index)
    }
    pub(crate) fn set(&self, which: i32, value: &SetValue) {
        self.op.set(which, value)
    }
    /// One call as the op makes its own.
    #[cfg(test)]
    pub(crate) fn call(&self, code: i32, obj: [Obj; 3], num: [i64; 2], data: &[u8], addr: [u8; 6]) -> Reply {
        self.op.call(code, obj, num, data, addr)
    }
    pub(crate) fn base_get(&self, which: i32) -> i64 {
        self.op.base_get(which)
    }
    pub(crate) fn base_set(&self, which: i32, num: i64, obj: Obj) {
        self.op.base_set(which, num, obj)
    }
}

/// Binds the C++ side's function (`host` its first argument) before any other call.
///
/// # Safety
/// `op` is a live op.
pub unsafe fn ee_won_hostop_bind(op: *const EeWonHostOp, f: EeWonHostFn, host: *mut c_void) {
    // SAFETY: the caller's live op
    unsafe { (*op).op.bind(f, host) }
}

/// Binds the game's C++ side: as [`ee_won_hostop_bind`] (the game binds no function: the C++ objects' calls are
/// answered over the core table, hostcore.rs; a driver's stand-in still sees them), and the calls that need no
/// C++ object (the clock, `rand`, an address resolved, the op's file, the files it measures, the web proxy host) are
/// answered in Rust (hostnative.rs) instead of sent; so are the op's own calls (hostbase.rs: its status and the
/// like, `ServerOp`'s members, the tracker, its completions, references), on its own objects: `self_op` (the
/// `AsyncOp*`), its `EeWonAsyncOp` and its tracker.
///
/// # Safety
/// `op` is a live op; `self_op`, `self_obj` and `tracker` the C++ op's own, alive as long as it.
pub unsafe fn ee_won_hostop_bind_native(
    op: *const EeWonHostOp,
    f: EeWonHostFn,
    host: *mut c_void,
    self_op: *mut c_void,
    self_obj: *const crate::opobj::EeWonAsyncOp,
    tracker: *const crate::opobj::EeWonOpTracker,
) {
    let own = crate::hostbase::Own { op: self_op as usize, obj: self_obj as usize, tracker: tracker as usize };
    crate::objreg::enter(self_op, crate::cppcore::EeWonCoreObject::HostOp, op.cast());
    // SAFETY: the caller's live op
    unsafe {
        (*op).op.bind(f, host);
        (*op).op.set_native(own);
    }
}

/// `RunHook`.
///
/// # Safety
/// `op` is a live, bound op.
pub unsafe fn ee_won_hostop_run(op: *const EeWonHostOp) {
    // SAFETY: as above
    unsafe { (*op).op.run() }
}

/// `CallbackHook(done, id)` for a tracked op, or a completion this op made (a timer's, a repeating receive's) with
/// its id: whether the op knew the id.
///
/// # Safety
/// `op` is a live, bound op; `done` the finished C++ op.
pub unsafe fn ee_won_hostop_callback(op: *const EeWonHostOp, id: i32, done: *mut c_void) -> bool {
    // SAFETY: as above
    unsafe { (*op).op.callback(id, Obj::of(done)) }
}

/// `CleanupHook`.
///
/// # Safety
/// `op` is a live, bound op.
pub unsafe fn ee_won_hostop_cleanup(op: *const EeWonHostOp) {
    // SAFETY: as above
    unsafe { (*op).op.cleanup() }
}

/// A result by number (the op's `EE_WON_*` constants).
///
/// # Safety
/// `op` is a live op.
pub unsafe fn ee_won_hostop_num(op: *const EeWonHostOp, which: i32, index: i64) -> i64 {
    // SAFETY: as above
    unsafe { (*op).op.num(which, index) }
}

/// `RustServerOp::AddrOf`: a new address (the caller's `IPAddr` takes it) from a result's six bytes; an invalid
/// address when the result is not six bytes.
///
/// # Safety
/// `op` is a live op.
pub unsafe fn ee_won_hostop_addr(op: *const EeWonHostOp, which: i32) -> *mut crate::ipobj::EeWonIpAddr {
    let mut a = crate::ipobj::EeWonIpAddr::default();
    // SAFETY: as above
    if let Some(Ok(six)) = unsafe { (*op).op.bytes(which, 0) }.map(|b| <[u8; 6]>::try_from(&b[..])) {
        a.set_six(&six);
    }
    Box::into_raw(Box::new(a))
}

/// `RustServerOp::GetHttpSocket`: the socket a result names (`which`: a `RefCount*` as a number) when it is
/// connected, else null (the result `which` is null or a live socket).
pub fn ee_won_hostop_connected_socket(op: &EeWonHostOp, which: i32) -> *mut c_void {
    let s = op.op.num(which, 0) as usize as *mut c_void;
    if crate::cppcore::socket(s).is_some_and(|x| x.is_connected()) {
        s
    } else {
        std::ptr::null_mut()
    }
}

/// A result's bytes by number, to `sink`: false (the sink not called) for none.
///
/// # Safety
/// `op` is a live op; `sink` takes `context`.
pub unsafe fn ee_won_hostop_bytes(
    op: *const EeWonHostOp,
    which: i32,
    index: i64,
    sink: EeWonByteSink,
    context: *mut c_void,
) -> bool {
    // SAFETY: as above
    match unsafe { (*op).op.bytes(which, index) } {
        Some(b) => {
            // SAFETY: the sink's contract
            unsafe { ffi::give(sink, context, &b) };
            true
        }
        None => false,
    }
}

/// A result list of directory entities by number (`EE_WON_REQOP_DIR_*`), each to `sink` in order, outside the op's
/// locks (the sink makes the C++ `DirEntity` objects); returns how many.
///
/// # Safety
/// `op` is a live op; `sink` takes `context`.
pub unsafe fn ee_won_hostop_entities(
    op: *const EeWonHostOp,
    which: i32,
    index: i64,
    sink: crate::dir::EeWonDirEntitySink,
    context: *mut c_void,
) -> usize {
    // SAFETY: as above
    let list = unsafe { (*op).op.entities(which, index) };
    for e in &list {
        // SAFETY: the sink's contract
        unsafe { crate::dir::give(e, sink, context) };
    }
    list.len()
}

/// A setter by number: the value as a number, bytes (`data`, `len`), an address's six bytes (`addr`, NULL: none) or
/// an object (the op takes its own reference).
///
/// # Safety
/// `op` is a live, bound op; `data` holds `len` bytes; `addr` is NULL or six bytes.
pub unsafe fn ee_won_hostop_set(
    op: *const EeWonHostOp,
    which: i32,
    num: i64,
    data: *const u8,
    len: usize,
    addr: *const u8,
    obj: *mut c_void,
) {
    let mut a = [0u8; 6];
    if !addr.is_null() {
        // SAFETY: six bytes (the contract)
        a.copy_from_slice(unsafe { std::slice::from_raw_parts(addr, 6) });
    }
    // SAFETY: as above
    let data = unsafe { ffi::bytes(data, len) };
    let v = SetValue { num, data, addr: a, obj: Obj::of(obj) };
    // SAFETY: as above
    unsafe { (*op).op.set(which, &v) }
}

/// Two object setters in order (R6 WON round 33: GetCertOp's constructor's server and auth contexts).
///
/// # Safety
/// As `ee_won_hostop_set`.
pub unsafe fn ee_won_hostop_set_two(
    op: *const EeWonHostOp,
    which1: i32,
    obj1: *mut c_void,
    which2: i32,
    obj2: *mut c_void,
) {
    // SAFETY: the caller's contract
    unsafe {
        ee_won_hostop_set(op, which1, 0, std::ptr::null(), 0, std::ptr::null(), obj1);
        ee_won_hostop_set(op, which2, 0, std::ptr::null(), 0, std::ptr::null(), obj2);
    }
}

/// The members, one line (the drivers' form).
pub fn ee_won_hostop_describe(op: &EeWonHostOp) -> String {
    op.op.describe()
}

/// Frees the op, releasing every object it holds through the bound function first.
///
/// # Safety
/// `op` is NULL or an op from one of the constructors, not used after.
pub unsafe fn ee_won_hostop_free(op: *mut EeWonHostOp) {
    if op.is_null() {
        return;
    }
    crate::objreg::leave(op as *const std::ffi::c_void);
    // SAFETY: the constructors' box
    let b = unsafe { Box::from_raw(op) };
    b.op.release_all();
}

/// Six bytes as hex (the drivers' form).
pub(crate) fn hex(d: &[u8]) -> String {
    if d.is_empty() {
        return "-".into();
    }
    d.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
#[path = "hostop_tests.rs"]
mod tests;
