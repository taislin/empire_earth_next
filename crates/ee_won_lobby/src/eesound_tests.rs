use super::*;
use std::cell::{Cell, RefCell};

thread_local! {
    static LOG: RefCell<Vec<(u32, isize)>> = const { RefCell::new(Vec::new()) };
    static MANAGERS: Cell<bool> = const { Cell::new(true) };
}

fn host(_obj: isize, op: EeWonEeSoundOp, a: isize, path: &[u8]) -> isize {
    LOG.with(|l| l.borrow_mut().push((op as u32, a)));
    match op {
        EeWonEeSoundOp::HasSoundManager => MANAGERS.with(|m| m.get()) as isize,
        EeWonEeSoundOp::Play => 77,
        EeWonEeSoundOp::Load => {
            assert_eq!(path, b"a.wav");
            0xFFFF_FFF0
        }
        _ => 0,
    }
}

fn take() -> Vec<(u32, isize)> {
    LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
}

#[test]
fn an_effect_plays_stops_and_unloads() {
    MANAGERS.with(|m| m.set(true));
    let p = EeWonEeSound::new(0, EeWonEeSoundKind::Effect, Some(host), 9);
    {
        assert_eq!(p.call(EeWonEeSoundCall::Field, 1), u32::MAX as isize);
        p.call(EeWonEeSoundCall::Play, 0);
        assert_eq!(p.call(EeWonEeSoundCall::Field, 1), 77);
        p.call(EeWonEeSoundCall::Resume, 0); // the base's empty one
        p.call(EeWonEeSoundCall::Stop, 0);
        p.call(EeWonEeSoundCall::Stop, 0); // not playing: no Stop op
        drop(p);
    }
    let h = EeWonEeSoundOp::HasSoundManager as u32;
    assert_eq!(
        take(),
        vec![
            (h, 0),
            (EeWonEeSoundOp::Play as u32, 9),
            (h, 0),
            (EeWonEeSoundOp::Stop as u32, 77),
            (h, 0),
            (h, 0),
            (EeWonEeSoundOp::Unload as u32, 9)
        ]
    );
}

#[test]
fn the_music_turns_the_volume() {
    MANAGERS.with(|m| m.set(true));
    let p = EeWonEeSound::new(0, EeWonEeSoundKind::Music, Some(host), 0);
    {
        p.call(EeWonEeSoundCall::Play, 0);
        p.call(EeWonEeSoundCall::Stop, 0);
        p.call(EeWonEeSoundCall::Resume, 0);
        drop(p);
    }
    let h = EeWonEeSoundOp::HasSoundManager as u32;
    assert_eq!(
        take(),
        vec![
            (h, 0),
            (EeWonEeSoundOp::MusicVolumeOn as u32, 0),
            (h, 0),
            (EeWonEeSoundOp::MusicVolumeOff as u32, 0),
            (h, 0),
            (EeWonEeSoundOp::MusicVolumeOn as u32, 0)
        ]
    );
}

#[test]
fn no_managers() {
    MANAGERS.with(|m| m.set(false));
    let p = EeWonEeSound::new(0, EeWonEeSoundKind::Effect, Some(host), 3);
    {
        p.call(EeWonEeSoundCall::Play, 0);
        assert_eq!(p.call(EeWonEeSoundCall::Field, 1), u32::MAX as isize);
        drop(p);
    }
    assert_eq!(ee_won_eesound_load(Some(host), b"a.wav\0suffix"), -1);
    MANAGERS.with(|m| m.set(true));
    assert_eq!(ee_won_eesound_load(Some(host), b"a.wav\0suffix"), 0xFFFF_FFF0);
    take();
}

#[test]
fn music_without_a_sound_manager_never_changes_the_volume() {
    MANAGERS.with(|m| m.set(false));
    take();
    let music = EeWonEeSound::new(0, EeWonEeSoundKind::Music, Some(host), 0);
    music.play();
    music.stop();
    let h = EeWonEeSoundOp::HasSoundManager as u32;
    assert_eq!(take(), [(h, 0), (h, 0)]);
}
