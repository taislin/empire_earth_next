use super::*;
use core::cell::RefCell;

/// One recorded call: the op, its words and floats.
type Call = (u32, i64, i64, [f32; 4]);

/// A host that records every call and answers from a table (op -> answer; 0 otherwise).
struct Rec {
    calls: RefCell<Vec<Call>>,
    answers: Vec<(u32, i64)>,
}

impl Rec {
    fn new(answers: &[(u32, i64)]) -> Self {
        Rec { calls: RefCell::new(Vec::new()), answers: answers.to_vec() }
    }
    fn ops(&self) -> Vec<(u32, i64, i64)> {
        self.calls.borrow().iter().map(|&(o, a, b, _)| (o, a, b)).collect()
    }
}

impl ShellHost for Rec {
    fn call(&self, _ctl: Cpp, op: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
        self.calls.borrow_mut().push((op, a, b, *f));
        self.answers.iter().find(|&&(o, _)| o == op).map_or(0, |&(_, r)| r)
    }
}

fn ctx(h: &Rec) -> Ctx<'_> {
    Ctx { ctl: core::ptr::null_mut(), host: h }
}

#[test]
fn a_form_kind_reaches_the_form_base_and_its_own_virtuals() {
    let h = Rec::new(&[(EE_SCREENS_SH_FORM_BASE + EE_SCREENS_SV_UPDATE_MOUSE, 7)]);
    let c = ctx(&h);
    let mut f = [1.0, 2.0, 3.0, 4.0];
    assert_eq!(c.form_base(EE_SCREENS_SV_UPDATE_MOUSE, 0, 0, &mut f), 7);
    c.form_self(EE_SCREENS_SV_OPEN);
    assert_eq!(
        h.ops(),
        vec![(EE_SCREENS_SH_FORM_BASE + EE_SCREENS_SV_UPDATE_MOUSE, 0, 0), (EE_SCREENS_SH_FORM_SELF, 32, 0)]
    );
    // the form ops sit above every control base call
    const { assert!(EE_SCREENS_SH_FORM_BASE > EE_SCREENS_SH_BASE + EE_SCREENS_SV_SET_RECTANGLE) };
    const { assert!(EE_SCREENS_SH_FORM_SELF < EE_SCREENS_SH_BASE) };
}
