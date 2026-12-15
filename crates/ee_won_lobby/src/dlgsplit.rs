//! Owned copies of restriction records returned by the routing service.

use ee_won_net::routeop::{EeWonRouteRecord, EE_WON_RTR_BAD_USER};
use std::ffi::c_void;

/// A restriction copied out of the routing operation before it is released.
pub(crate) struct BadUserRec {
    pub name: Vec<u16>,
    pub user_id: u32,
    pub expiration: u32,
    pub comment: Vec<u16>,
}

impl BadUserRec {
    /// The record's copy.
    ///
    /// # Safety
    /// The record's text pointers hold their lengths' units (or are NULL with length 0).
    pub(crate) unsafe fn of(r: &EeWonRouteRecord) -> Self {
        let units = |p: *const u16, n: usize| {
            if p.is_null() || n == 0 {
                Vec::new()
            } else {
                // SAFETY: the contract
                unsafe { std::slice::from_raw_parts(p, n) }.to_vec()
            }
        };
        Self {
            name: units(r.name, r.name_len),
            user_id: r.user_id,
            expiration: r.expiration,
            comment: units(r.comment, r.comment_len),
        }
    }
}

/// The bad user records of a routing op, copied.
pub(crate) fn route_bad_users(op: *const c_void) -> Vec<BadUserRec> {
    unsafe extern "C" fn sink(context: *mut c_void, r: *const EeWonRouteRecord) {
        // SAFETY: the vector below; a record the op gives for the call
        unsafe { (*(context as *mut Vec<BadUserRec>)).push(BadUserRec::of(&*r)) }
    }
    let mut recs: Vec<BadUserRec> = Vec::new();
    if !op.is_null() {
        // SAFETY: the routing op the dialog was given (its Rust object), the sink above
        unsafe {
            ee_won_net::routeop::ee_won_routeop_records(
                op as *const ee_won_net::routeop::EeWonRouteOp,
                EE_WON_RTR_BAD_USER,
                sink,
                &mut recs as *mut Vec<BadUserRec> as *mut c_void,
            )
        };
    }
    recs
}

#[cfg(test)]
#[path = "dlgsplit_tests.rs"]
mod tests;
