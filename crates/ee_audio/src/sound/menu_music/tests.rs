//! Replay the original UIManager music operations against the game's music state machine.
//! The unmodified trace includes separate input method trials, which never play audio.

use super::*;

const GOLDEN: &str = include_str!("golden_media.txt");

fn h(v: f32) -> String {
    format!("{:08x}", v.to_bits())
}
fn fx(s: &str) -> f32 {
    f32::from_bits(u32::from_str_radix(s, 16).unwrap())
}
const TRACKS: [&str; 8] = [
    "Sounds\\Menu.mp3",
    "sounds\\menu.mp3",
    "sounds\\BAD.mp3",
    "sounds\\game1.mp3",
    "SOUNDS\\GAME1.MP3",
    "sounds\\eeintro.mp3",
    "none",
    "",
];

/// The driver's globals: the sound ids and the instances run on across the managers.
struct Sound {
    next_sample: i32,
    nodes: Vec<u64>, // reference counts
    play_fails: bool,
}

struct World {
    sound: Sound,
    has_sound: bool,
    volume: f32,
    name: Vec<u8>,
    id: i32,
    start: bool,
    stop: bool,
    instance: Instance,
    log: Vec<String>,
}

fn node(i: Instance) -> i64 {
    if i == 0 {
        -1
    } else {
        i as i64 - 1
    }
}

impl World {
    fn dump(&mut self) {
        let refs = if self.instance == 0 { 0 } else { self.sound.nodes[node(self.instance) as usize] };
        let line = format!(
            "  state volume {} name [{}] id {} start {} stop {} instance {} refs {} open 0 draw 0",
            h(self.volume),
            String::from_utf8_lossy(&self.name),
            self.id,
            self.start as u8,
            self.stop as u8,
            node(self.instance),
            refs,
        );
        self.log.push(line);
    }
}

impl MusicHost for World {
    fn has_sound_manager(&self) -> bool {
        self.has_sound
    }
    fn volume(&self) -> f32 {
        self.volume
    }
    fn set_volume(&mut self, v: f32) {
        self.volume = v;
    }
    fn file_name(&self) -> Vec<u8> {
        self.name.clone()
    }
    fn set_file_name(&mut self, name: &[u8]) {
        self.name = name.to_vec();
    }
    fn lower(&self, name: &[u8]) -> Vec<u8> {
        name.to_ascii_lowercase()
    }
    fn music_id(&self) -> i32 {
        self.id
    }
    fn set_music_id(&mut self, id: i32) {
        self.id = id;
    }
    fn start_flag(&self) -> bool {
        self.start
    }
    fn set_start_flag(&mut self, v: bool) {
        self.start = v;
    }
    fn stop_flag(&self) -> bool {
        self.stop
    }
    fn set_stop_flag(&mut self, v: bool) {
        self.stop = v;
    }
    fn instance(&self) -> Instance {
        self.instance
    }
    fn set_instance_field(&mut self, i: Instance) {
        self.instance = i;
    }
    fn reference(&mut self, i: Instance) {
        self.sound.nodes[node(i) as usize] += 1;
    }
    fn dereference(&mut self, i: Instance) {
        self.sound.nodes[node(i) as usize] -= 1;
    }
    fn stop(&mut self, i: Instance) {
        self.log.push(format!("  stop {}", node(i)));
    }
    fn unload(&mut self, id: i32) {
        self.log.push(format!("  unload {id}"));
    }
    fn load(&mut self, name: &[u8]) -> i32 {
        let id = if name.windows(3).any(|w| w == b"BAD") {
            -1
        } else {
            self.sound.next_sample += 1;
            self.sound.next_sample - 1
        };
        self.log.push(format!("  load [{}] = {id}", String::from_utf8_lossy(name)));
        id
    }
    fn play(&mut self, id: i32, volume: f32) -> Instance {
        if self.sound.play_fails || self.sound.nodes.len() == 64 {
            self.log.push(format!("  play {id} {} = none", h(volume)));
            return 0;
        }
        self.sound.nodes.push(100);
        let n = self.sound.nodes.len();
        self.log.push(format!("  play {id} {} = {}", h(volume), n - 1));
        n
    }
    fn set_parameters(&mut self, i: Instance, volume: f32) {
        self.log.push(format!("  params {} {}", node(i), h(volume)));
    }
    fn lock(&mut self) {
        self.log.push("  lock".into());
    }
    fn unlock(&mut self) {
        self.log.push("  unlock".into());
    }
}

#[test]
fn replays_the_cpp_menu_music() {
    let mut out: Vec<String> = Vec::new();
    let mut w: Option<World> = None;
    let mut music = false;
    let golden: Vec<_> = GOLDEN
        .lines()
        .filter(|line| {
            if line.starts_with("manager ") {
                music = line.contains(" ime 0 ");
            }
            music
        })
        .collect();
    assert_eq!(golden.iter().filter(|line| line.starts_with("manager ")).count(), 17);
    assert_eq!(golden.iter().filter(|line| !line.starts_with(' ')).count(), 17 * 31);
    for &line in &golden {
        if line.starts_with("  ") {
            continue;
        }
        if let Some(w) = w.as_mut() {
            out.append(&mut w.log);
        }
        out.push(line.to_string());
        let t: Vec<&str> = line.split(' ').collect();
        if t[0] == "manager" {
            // the driver's sound ids and instances run on across the managers
            let sound =
                w.take().map_or(Sound { next_sample: 5, nodes: Vec::new(), play_fails: false }, |old| old.sound);
            w = Some(World {
                sound,
                has_sound: t[3] == "1",
                volume: fx(t[5]),
                name: Vec::new(),
                id: -1,
                start: false,
                stop: false,
                instance: 0,
                log: Vec::new(),
            });
            continue;
        }
        let w = w.as_mut().unwrap();
        let fails = |t: &[&str]| t.last() == Some(&"1");
        match t[0] {
            "volume" => {
                w.sound.play_fails = fails(&t);
                set_music_volume(w, fx(t[1]));
            }
            "start" => {
                w.sound.play_fails = fails(&t);
                start_music(w, TRACKS[t[1].parse::<usize>().unwrap()].as_bytes());
            }
            "stop" => {
                w.sound.play_fails = fails(&t);
                stop_music(w);
            }
            "update" => {
                w.sound.play_fails = fails(&t);
                // UpdateKeyboard and UpdateMouse lock and find no form; the events (none) and the music, locked
                for _ in 0..2 {
                    MusicHost::lock(w);
                    MusicHost::unlock(w);
                }
                MusicHost::lock(w);
                update_music(w);
                MusicHost::unlock(w);
            }
            "remove-stop" => remove_and_stop_sound_instance(w),
            "instance" => {
                let k: i64 = t[1].parse().unwrap();
                set_sound_instance(w, if k < 0 { 0 } else { (k + 1) as Instance });
            }
            other => panic!("unknown line {other}"),
        }
        w.dump();
    }
    if let Some(w) = w.as_mut() {
        out.append(&mut w.log);
    }
    for (i, (a, b)) in out.iter().zip(golden.iter()).enumerate() {
        assert_eq!(a, b, "line {}", i + 1);
    }
    assert_eq!(out.len(), golden.len());
}
