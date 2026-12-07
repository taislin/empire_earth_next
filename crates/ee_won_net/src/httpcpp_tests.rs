//! The HTTP engine's native calls without objects behind them (the defaults: no lock taken, an empty host, no
//! socket, no connection), the clock, and the hosts' wiring.

use super::*;
use crate::cppcore::tests::LOCK;

#[test]
fn defaults_without_objects() {
    let _l = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let none = HttpObj(0x7777_0010usize as *mut c_void);
    let conn = NativeHttpConn(none);
    let sess = NativeHttpSession(none);
    conn.lock();
    conn.unlock();
    assert_eq!(sess.op_host(none), Vec::<u8>::new());
    assert!(conn.op_socket(none).is_none());
    assert_eq!(sess.conn_num_ops(none), 0);
    sess.conn_kill(none);
    sess.conn_queue_op(none, none);
    conn.op_set_mode(none, 2);
    conn.op_prepare(none, None);
    conn.op_run_async(none);
    conn.socket_kill(none);
}

#[test]
fn the_clock_is_unix_seconds() {
    let conn = NativeHttpConn(HttpObj::NULL);
    let t = conn.now();
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64;
    assert!((now - t).abs() <= 1);
}

#[test]
fn the_hosts_carry_their_object() {
    let c = NativeHttpConn(HttpObj(0x20usize as *mut c_void));
    assert_eq!(c.0.ptr() as usize, 0x20);
    let s = NativeHttpSession(HttpObj(0x30usize as *mut c_void));
    assert_eq!(s.0.ptr() as usize, 0x30);
}
