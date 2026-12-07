//! `GetCertOp` (WONAuth/GetCertOp.cpp) as a Rust object: the op's members (the auth context, the session key, the
//! key block, the server clock delta, the peer data, the challenge seed, the new password, the create-account
//! flag, the state, the error list and the community status list) and every step of the op: `RunHook`,
//! `CleanupHook`, `Reset`, `GetNextRequest`, the three requests and `CheckResponse` with the key block reply, the
//! login challenge and the login reply (the reads are `cert.rs`'s).
//!
//! The C++ class stays a `ServerRequestOp` (its base's exchange calls these steps through its virtuals) and keeps
//! no state of its own. The objects the op holds or makes (the auth context, key blocks, certificates, peer data,
//! the private key) are C++ objects reached through [`EeWonGetCertHooks`]; the session key is this object's
//! `Blowfish` (a driver hands stand-in key hooks instead). The base class's `RunHook`, `CleanupHook` and `Finish`
//! are the C++ side's last statements, after the call: no step here calls back into the op. A read past the
//! reply's end (`ReadBufferException` in the original) comes back as `cut`, every reference released, and the
//! C++ throws.
//!
//! The behaviour is `golden_getcert.txt` (whole-op sequences over the original's statements, recorded first) and
//! `golden_cert.txt` (the reads). Reached by nothing in the game: the WON servers are gone.

// i32 is 32 bits on Windows: its casts from and to i32 are needed elsewhere
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;
use std::ptr;

use crate::cert::{self, EeWonCertEvent};

/// A C++ `RefCount*` (NULL for none).
pub(crate) type Obj = *mut c_void;

pub(crate) const GETTING_PUB_KEYS: i32 = 1;
pub(crate) const GETTING_CHALLENGE: i32 = 2;

const ST_SUCCESS: i32 = 0;
const ST_TRY_NEXT_SERVER: i32 = 100057;
const ST_SEND: i32 = 100058;
const ST_RECV: i32 = 100059;
const ST_PUB_KEY_ENCRYPT_FAILURE: i32 = 100065;
const ST_UNEXPECTED_LOGIN_CHALLENGE: i32 = 100069;
const ST_NEED_VERIFIER_KEY: i32 = 100070;
const ST_INVALID_CERTIFICATE: i32 = 100072;
const ST_INVALID_PUB_KEY_BLOCK: i32 = 100073;
const ST_DECRYPT_FAILURE: i32 = 100074;
const ST_INVALID_PRIVATE_KEY: i32 = 100075;
const ST_INVALID_SECRET_CONFIRM: i32 = 100076;
const ST_MISSING_CERTIFICATE: i32 = 100077;

/// The first certificate (`AuthCertificate`) and the second (`Auth2Certificate`): the hooks' `kind`.
pub(crate) const CERT1: i32 = 1;
pub(crate) const CERT2: i32 = 2;

/// What the op does to the C++ objects, in the original's statements. `ctx` is the auth context; every `Obj` a
/// hook returns carries one reference for the caller unless it says "borrowed".
pub(crate) trait Env {
    fn add_ref(&mut self, o: Obj);
    fn release(&mut self, o: Obj);
    /// `AuthContext::GetVerifierKey().IsPublic()`
    fn verifier_public(&mut self, ctx: Obj) -> bool;
    /// `ctx->GetPeerData()` (a reference)
    fn ctx_peer(&mut self, ctx: Obj) -> Obj;
    /// `peer->GetPubKeyBlock()` (borrowed)
    fn peer_block(&mut self, peer: Obj) -> Obj;
    /// `peer->GetAuthDelta()`
    fn peer_delta(&mut self, peer: Obj) -> i64;
    /// `ctx->LoadSecretList()`
    fn load_secrets(&mut self, ctx: Obj);
    /// the op's `GetStatus()`
    fn op_status(&mut self) -> i32;
    /// `block->IsValid()`
    fn block_valid(&mut self, block: Obj) -> bool;
    /// `ctx->SetPeerData(new AuthPeerData(block))`
    fn set_peer_from_block(&mut self, ctx: Obj, block: Obj);
    /// `block->GetId()`
    fn block_id(&mut self, block: Obj) -> u16;
    /// `block->GetCurrentKey().Encrypt(data)`: None for NULL
    fn block_encrypt(&mut self, block: Obj, data: &[u8]) -> Option<Vec<u8>>;
    /// `mSessionKey.Create(n)`
    fn key_create(&mut self, n: i32);
    /// `mSessionKey.GetKey()`, `GetKeyLen()` bytes
    fn key(&mut self) -> Vec<u8>;
    /// `mSessionKey.Encrypt`: None for NULL
    fn key_encrypt(&mut self, data: &[u8]) -> Option<Vec<u8>>;
    /// `mSessionKey.Decrypt`: None for NULL
    fn key_decrypt(&mut self, data: &[u8]) -> Option<Vec<u8>>;
    /// `ctx->GetUserName()` as UTF-16 LE bytes
    fn user(&mut self, ctx: Obj) -> Vec<u8>;
    /// `ctx->GetPassword()` as UTF-16 LE bytes
    fn password(&mut self, ctx: Obj) -> Vec<u8>;
    /// what `ctx->AppendCommunityData` appends
    fn community(&mut self, ctx: Obj) -> Vec<u8>;
    /// what `ctx->AppendHashes(seed)` appends
    fn hashes(&mut self, ctx: Obj, seed: &[u8]) -> Vec<u8>;
    /// `mRequest = new ByteBuffer(message)`
    fn set_request(&mut self, message: &[u8]);
    /// `mResponse`'s bytes
    fn response(&mut self) -> Vec<u8>;
    /// `SetLastServerError`
    fn set_last_error(&mut self, status: i32);
    /// `return InvalidReplyHeader()`
    fn invalid_header(&mut self) -> i32;
    /// `ctx->AddSecret(seed)`
    fn add_secret(&mut self, ctx: Obj, seed: &[u8]);
    /// `ctx->RemoveSecret(seed)`
    fn remove_secret(&mut self, ctx: Obj, seed: &[u8]);
    /// `new AuthCertificate(data)` (`CERT1`) or `new Auth2Certificate(data)` (`CERT2`)
    fn new_cert(&mut self, kind: i32, data: &[u8]) -> Obj;
    /// `cert->IsValid()`
    fn cert_valid(&mut self, kind: i32, cert: Obj) -> bool;
    /// `block->Verify(cert)`
    fn block_verify(&mut self, block: Obj, kind: i32, cert: Obj) -> bool;
    /// `cert->ComputeAuthDelta()`
    fn cert_delta(&mut self, kind: i32, cert: Obj) -> i64;
    /// `cert->GetIssueTime()`, `cert->GetExpireTime()`
    fn cert_times(&mut self, kind: i32, cert: Obj) -> (i64, i64);
    /// `new AuthPubKeyBlock(data)`
    fn new_block(&mut self, data: &[u8]) -> Obj;
    /// `block->IsValidAndVerified(ctx->GetVerifierKey())`
    fn block_verified(&mut self, block: Obj, ctx: Obj) -> bool;
    /// `ctx->CommitSecrets(time, duration)`
    fn commit(&mut self, ctx: Obj, time: i64, duration: i64);
    /// a local `ElGamal` (not a `RefCount`)
    fn priv_new(&mut self) -> *mut c_void;
    /// `key.SetPrivateKey(data)`
    fn priv_set(&mut self, key: *mut c_void, data: &[u8]) -> bool;
    fn priv_free(&mut self, key: *mut c_void);
    /// `new AuthPeerData(cert1, block, key, delta, cert2)`
    fn new_peer(&mut self, cert1: Obj, block: Obj, key: *mut c_void, delta: i64, cert2: Obj) -> Obj;
    /// `ctx->SetPassword(password)` (UTF-16 LE bytes)
    fn set_password(&mut self, ctx: Obj, password: &[u8]);
    /// `ctx->SetPeerData(peer)`
    fn set_peer(&mut self, ctx: Obj, peer: Obj);
    /// `ctx->ClearOneTimeData()`
    fn clear_one_time(&mut self, ctx: Obj);
}

/// `COMMUNITY_STATUS`: the name as UTF-16 LE bytes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Community {
    pub(crate) status: i16,
    pub(crate) id: u32,
    pub(crate) name: Vec<u8>,
}

/// A read past the reply's end: the C++ throws `ReadBufferException`.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Cut;

/// The op's members (the session key apart: see [`EeWonGetCert`]).
pub(crate) struct GetCert {
    pub(crate) context: Obj,
    pub(crate) key_block: Obj,
    /// left untouched by the constructor in the original (0 here)
    pub(crate) auth_delta: i64,
    pub(crate) peer: Obj,
    pub(crate) seed: Vec<u8>,
    /// UTF-16 LE bytes
    pub(crate) new_password: Vec<u8>,
    pub(crate) create_account: bool,
    /// left untouched by the constructor in the original (`GETTING_PUB_KEYS` here; RunHook's base starts with
    /// `Reset`)
    pub(crate) state: i32,
    pub(crate) errors: Vec<Vec<u8>>,
    pub(crate) communities: Vec<Community>,
}

/// `slot = o` as a `SmartPtr` assignment: the new reference taken before the old one is let go.
fn assign<E: Env>(env: &mut E, slot: &mut Obj, o: Obj) {
    if !o.is_null() {
        env.add_ref(o);
    }
    let old = std::mem::replace(slot, o);
    if !old.is_null() {
        env.release(old);
    }
}

/// `slot = new X(...)`: `o` carries the reference the slot keeps.
fn adopt<E: Env>(env: &mut E, slot: &mut Obj, o: Obj) {
    let old = std::mem::replace(slot, o);
    if !old.is_null() {
        env.release(old);
    }
}

fn span(m: &[u8], at: u32, len: usize) -> &[u8] {
    let at = (at as usize).min(m.len());
    &m[at..(at + len).min(m.len())]
}

/// `HandleLoginReply`'s locals, released as the original's destructors ran (the key, then the certificates).
struct Locals {
    cert1: Obj,
    cert2: Obj,
    key: *mut c_void,
}

impl GetCert {
    /// `GetCertOp(context)`: `context` carries the reference the op keeps.
    pub(crate) fn new(context: Obj) -> GetCert {
        GetCert {
            context,
            key_block: ptr::null_mut(),
            auth_delta: 0,
            peer: ptr::null_mut(),
            seed: Vec::new(),
            new_password: Vec::new(),
            create_account: false,
            state: GETTING_PUB_KEYS,
            errors: Vec::new(),
            communities: Vec::new(),
        }
    }

    /// The destructor's releases.
    #[cfg(test)]
    pub(crate) fn release_all<E: Env>(&mut self, env: &mut E) {
        for o in [&mut self.peer, &mut self.key_block, &mut self.context] {
            let old = std::mem::replace(o, ptr::null_mut());
            if !old.is_null() {
                env.release(old);
            }
        }
    }

    /// `SetAuthContext`.
    pub(crate) fn set_context<E: Env>(&mut self, env: &mut E, context: Obj) {
        assign(env, &mut self.context, context);
    }

    /// The test drivers' setup: the key block a scenario starts with.
    #[cfg(test)]
    pub(crate) fn set_key_block<E: Env>(&mut self, env: &mut E, block: Obj) {
        assign(env, &mut self.key_block, block);
    }

    /// `RunHook`: Some(status) to `Finish` with, None to go on to `ServerRequestOp::RunHook`.
    pub(crate) fn run_hook<E: Env>(&mut self, env: &mut E) -> Option<i32> {
        if !env.verifier_public(self.context) {
            return Some(ST_NEED_VERIFIER_KEY);
        }
        let peer = env.ctx_peer(self.context);
        let block = env.peer_block(peer);
        assign(env, &mut self.key_block, block);
        self.auth_delta = env.peer_delta(peer);
        env.load_secrets(self.context);
        if !peer.is_null() {
            env.release(peer);
        }
        None
    }

    /// `CleanupHook` before `ServerRequestOp::CleanupHook` (the C++ side's next statement). A NULL key block
    /// (RunHook finished before it set one: the original dereferenced NULL) is not valid.
    pub(crate) fn cleanup_hook<E: Env>(&mut self, env: &mut E) {
        if env.op_status() != ST_SUCCESS && !self.key_block.is_null() && env.block_valid(self.key_block) {
            let peer = env.ctx_peer(self.context);
            let block = env.peer_block(peer);
            let peer_valid = !block.is_null() && env.block_valid(block);
            if !peer.is_null() {
                env.release(peer);
            }
            if !peer_valid {
                env.set_peer_from_block(self.context, self.key_block);
            }
        }
    }

    /// `Reset`.
    pub(crate) fn reset(&mut self) {
        self.state = GETTING_PUB_KEYS;
        self.seed.clear();
        self.errors.clear();
        self.communities.clear();
    }

    /// `GetNextRequest`.
    pub(crate) fn get_next_request<E: Env>(&mut self, env: &mut E) -> i32 {
        if self.key_block.is_null() || !env.block_valid(self.key_block) {
            self.send_pub_key_request(env)
        } else if self.state == GETTING_CHALLENGE {
            self.send_login_confirm(env)
        } else {
            self.send_login_request(env)
        }
    }

    fn send_pub_key_request<E: Env>(&mut self, env: &mut E) -> i32 {
        self.state = GETTING_PUB_KEYS;
        env.set_request(&cert::request(cert::EE_WON_CERT_REQ_PUBKEYS, 0, &[], &[]));
        ST_RECV
    }

    fn send_login_request<E: Env>(&mut self, env: &mut E) -> i32 {
        let key_id = env.block_id(self.key_block) as i16;
        env.key_create(8);
        let key = env.key();
        let Some(encrypted_key) = env.block_encrypt(self.key_block, &key) else {
            return ST_PUB_KEY_ENCRYPT_FAILURE;
        };
        let user = units(&env.user(self.context));
        let password = units(&env.password(self.context));
        let key_id2 = env.block_id(self.key_block) as i16;
        let first = [key.first().copied().unwrap_or(0), key.get(1).copied().unwrap_or(0)];
        let mut login =
            cert::login_data(first, key_id2, self.create_account, &user, &password, &units(&self.new_password));
        login.extend_from_slice(&env.community(self.context));
        // the original dereferenced the NULL an encryption without a key returns; empty here
        let encrypted_login = env.key_encrypt(&login).unwrap_or_default();
        env.set_request(&cert::request(cert::EE_WON_CERT_REQ_LOGIN, key_id, &encrypted_key, &encrypted_login));
        self.state = GETTING_CHALLENGE;
        ST_RECV
    }

    fn send_login_confirm<E: Env>(&mut self, env: &mut E) -> i32 {
        let block = env.hashes(self.context, &self.seed);
        let encrypted = env.key_encrypt(&block).unwrap_or_default();
        env.set_request(&cert::request(cert::EE_WON_CERT_REQ_CONFIRM, 0, &encrypted, &[]));
        ST_RECV
    }

    fn try_next<E: Env>(env: &mut E, error: i32) -> i32 {
        env.set_last_error(error);
        ST_TRY_NEXT_SERVER
    }

    /// `CheckResponse`.
    pub(crate) fn check_response<E: Env>(&mut self, env: &mut E) -> Result<i32, Cut> {
        let m = env.response();
        let ev = cert::reply(&m, self.state);
        let e = ev[0];
        match e.tag {
            cert::EE_WON_CERT_INVALID_HEADER => Ok(env.invalid_header()),
            cert::EE_WON_CERT_SERVER_ERROR => Ok(Self::try_next(env, e.num)),
            cert::EE_WON_CERT_KEY_BLOCK => {
                let block = env.new_block(span(&m, e.at, e.len as usize));
                let r = if !env.block_verified(block, self.context) {
                    Self::try_next(env, ST_INVALID_PUB_KEY_BLOCK)
                } else {
                    assign(env, &mut self.key_block, block);
                    ST_SEND
                };
                if !block.is_null() {
                    env.release(block);
                }
                Ok(r)
            }
            cert::EE_WON_CERT_UNEXPECTED_CHALLENGE => Ok(Self::try_next(env, ST_UNEXPECTED_LOGIN_CHALLENGE)),
            cert::EE_WON_CERT_CHALLENGE => self.login_challenge(env, span(&m, e.at, e.len as usize)),
            cert::EE_WON_CERT_LOGIN_STATUS => {
                let mut l = Locals { cert1: ptr::null_mut(), cert2: ptr::null_mut(), key: env.priv_new() };
                let r = self.login_reply(env, &m, &ev, &mut l);
                env.priv_free(l.key);
                for o in [l.cert2, l.cert1] {
                    if !o.is_null() {
                        env.release(o);
                    }
                }
                r
            }
            _ => Err(Cut),
        }
    }

    fn login_challenge<E: Env>(&mut self, env: &mut E, data: &[u8]) -> Result<i32, Cut> {
        let Some(d) = env.key_decrypt(data) else {
            return Ok(Self::try_next(env, ST_DECRYPT_FAILURE));
        };
        if d.len() < 16 {
            return Err(Cut);
        }
        self.seed = d[..16].to_vec();
        env.add_secret(self.context, &self.seed);
        Ok(ST_SEND)
    }

    fn login_reply<E: Env>(
        &mut self,
        env: &mut E,
        m: &[u8],
        ev: &[EeWonCertEvent],
        l: &mut Locals,
    ) -> Result<i32, Cut> {
        let status = ev[0].num;
        if status < 0 {
            if !self.seed.is_empty() {
                env.remove_secret(self.context, &self.seed);
            }
            if status == -1 {
                return Ok(Self::try_next(env, status));
            }
        }

        let mut delta = 0i64;
        let mut i = 1;
        while i < ev.len() && ev[i].tag != cert::EE_WON_CERT_REST {
            let e = ev[i];
            let data = span(m, e.at, e.len as usize);
            match e.tag {
                cert::EE_WON_CERT_CUT => return Err(Cut),
                cert::EE_WON_CERT_ERROR => self.errors.push(data.to_vec()),
                cert::EE_WON_CERT_COMMUNITY => {
                    let mut c = Community::default();
                    if e.kind >= 1 {
                        c.status = e.num as i16;
                    }
                    if e.kind >= 2 {
                        c.id = e.id;
                    }
                    if e.kind >= 3 {
                        c.name = span(m, e.at, 2 * e.len as usize).to_vec();
                    }
                    self.communities.push(c);
                }
                _ => match e.kind {
                    1 | 6 => {
                        let (kind, slot) = if e.kind == 1 { (CERT1, &mut l.cert1) } else { (CERT2, &mut l.cert2) };
                        let c = env.new_cert(kind, data);
                        adopt(env, slot, c);
                        if !env.cert_valid(kind, c) || !env.block_verify(self.key_block, kind, c) {
                            return Ok(Self::try_next(env, ST_INVALID_CERTIFICATE));
                        }
                        delta = env.cert_delta(kind, c);
                    }
                    3 => {
                        let block = env.new_block(data);
                        let ok = env.block_verified(block, self.context);
                        let r = if ok {
                            assign(env, &mut self.key_block, block);
                            None
                        } else {
                            Some(Self::try_next(env, ST_INVALID_PUB_KEY_BLOCK))
                        };
                        if !block.is_null() {
                            env.release(block);
                        }
                        if let Some(r) = r {
                            return Ok(r);
                        }
                    }
                    _ => {}
                },
            }
            i += 1;
        }
        if i == ev.len() {
            return Err(Cut);
        }
        if status < 0 {
            return Ok(status);
        }

        // the secrets committed on the auth server's clock: the times of the certificate read (the original took
        // the other one's, a NULL dereference unless both came; with both it used the first's, as here; with
        // none it passed an indeterminate duration)
        let (time, duration) = if !l.cert1.is_null() {
            let (t, x) = env.cert_times(CERT1, l.cert1);
            (t, x - t)
        } else if !l.cert2.is_null() {
            let (t, x) = env.cert_times(CERT2, l.cert2);
            (t, x - t)
        } else {
            (0, 0)
        };
        env.commit(self.context, time, duration);

        let rest = ev[i];
        let Some(d) = env.key_decrypt(span(m, rest.at, rest.len as usize)) else {
            return Ok(Self::try_next(env, ST_DECRYPT_FAILURE));
        };
        for e in cert::decrypted(&d) {
            if e.tag == cert::EE_WON_CERT_CUT {
                return Err(Cut);
            }
            let data = span(&d, e.at, e.len as usize);
            if e.kind == 2 {
                if !env.priv_set(l.key, data) {
                    return Ok(Self::try_next(env, ST_INVALID_PRIVATE_KEY));
                }
            } else if e.kind == 4 {
                let key = env.key();
                if data.len() != key.len() + 2 || data[2..] != key[..] {
                    return Ok(Self::try_next(env, ST_INVALID_SECRET_CONFIRM));
                }
            }
        }

        if l.cert1.is_null() || l.cert2.is_null() {
            return Ok(Self::try_next(env, ST_MISSING_CERTIFICATE));
        }
        let peer = env.new_peer(l.cert1, self.key_block, l.key, delta, l.cert2);
        adopt(env, &mut self.peer, peer);
        if !self.new_password.is_empty() {
            env.set_password(self.context, &self.new_password);
        }
        env.set_peer(self.context, self.peer);
        env.clear_one_time(self.context);
        Ok(ST_SUCCESS)
    }
}

fn units(b: &[u8]) -> Vec<u16> {
    b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect()
}

#[cfg(test)]
#[path = "getcert_tests.rs"]
mod tests;
