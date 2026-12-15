//! The campaign host (sim round 2; was `Campaign/EECampaignProgress.cpp`, now deleted): answers every
//! [`crate::campaign::EeCampaignCpp`] operation involving a file or a game service.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ptr::addr_of;

use crate::screens::file_archive;
use ee_base::fs::spec::EeFsSpec;
use ee_base::fs::{status, CppFile};
use ee_base::ustring::{startup_path, OwnedUString};

use crate::campaign::{path_find_file, EeCampaignCpp as O};
use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::globals as g;
use crate::gamecpp::startup::with_data_path;
use crate::gamecpp::wstr;
use crate::screens::fs_direct;

/// The editor keeps one selection across screen transitions and scenario saves.
pub(crate) fn editor_campaign() -> usize {
    static EDITOR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *EDITOR.get_or_init(crate::campaign::campaign_new)
}

const IDS_FILE_COULDNT_BE_OPENED: i64 = 7152;
const IDS_THERE_WAS_ERROR_READING_TAG: i64 = 7164;

/// `sprintf(out, format, first, second)` where `format` has at most two `%s` specifiers.
fn format_two_s(format: &[u8], first: &[u8], second: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(format.len() + first.len() + second.len());
    let mut i = 0;
    let mut arg = 0u8;
    while i < format.len() {
        if format[i] == b'%' && i + 1 < format.len() {
            match format[i + 1] {
                b's' => {
                    match arg {
                        0 => out.extend_from_slice(first),
                        1 => out.extend_from_slice(second),
                        _ => {}
                    }
                    arg += 1;
                    i += 2;
                    continue;
                }
                b'%' => {
                    out.push(b'%');
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        out.push(format[i]);
        i += 1;
    }
    out
}

/// Answers one [`crate::campaign::EeCampaignCpp`] operation.
pub(crate) fn answer(op: O<'_>, p: usize, output: &mut Vec<u8>) -> i64 {
    match op {
        O::StartupVolume => {
            output.extend_from_slice(startup_path(false).bytes());
            0
        }
        O::StartupDirectory => {
            output.extend_from_slice(startup_path(true).bytes());
            0
        }
        O::ArchiveExtension => {
            output.extend_from_slice(&wstr::narrow::bytes(addr_of!(gobj::gU530B88) as usize));
            0
        }
        O::SpecDelete => {
            fs_direct::spec_delete(p);
            0
        }
        O::SpecRemove => CppFile(p as *mut _).delete() as i64,
        O::ArchiveNew => file_archive::create(Some(CppFile(p as *mut _).as_file().as_spec())) as i64,
        O::ArchiveOpen => fs_direct::cem_archive_open(p),
        O::ArchiveClose => {
            fs_direct::cem_archive_close(p);
            0
        }
        O::ArchiveDelete => {
            fs_direct::archive_delete(p);
            0
        }
        O::AvailablePoints => {
            let pl = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
            ee_sim::units::player_objects::with_player_civ(pl as u64, |_, civ| civ.mAvailablePoints as i64)
                .unwrap_or_default()
        }
        O::AddPoints(points) => {
            let pl = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
            crate::civilization::ee_gamecpp_civ_add_points(pl as u64, points as i32);
            0
        }
        O::CivBuilderEdit => {
            crate::screens::civ_whole_ffi::ee_screens_cb_edit_current();
            0
        }
        O::CivBuilderSave(value) => {
            let bytes = value.to_bytes();
            crate::screens::civ_whole_ffi::ee_screens_cb_save_civilization(bytes, true) as i64
        }
        O::ApplyCivilization(value) => {
            let text = value.to_bytes();
            let pl = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
            crate::screens::civ_whole_ffi::apply_civilization_file(text, pl) as i64
        }
        O::DataPathFindFile(name, out) => {
            *out = 0;
            i64::from(with_data_path(|path| path_find_file(path, name, out)).unwrap_or(status::NOT_FOUND))
        }
        O::DataPathExists(value) => {
            i64::from(with_data_path(|path| path.has_file_bytes(value.to_bytes())) == Some(status::OK))
        }
        O::ErrorReadingTag => {
            wstr::resource(p, IDS_THERE_WAS_ERROR_READING_TAG);
            0
        }
        O::ErrorCouldntOpen => {
            wstr::resource(p, IDS_FILE_COULDNT_BE_OPENED);
            0
        }
        O::WideAppend(value) => {
            wstr::append(p, value.to_bytes());
            0
        }
        O::ScenarioExtension => {
            output.extend_from_slice(&wstr::narrow::bytes(addr_of!(gobj::gScenarioExtension) as usize));
            0
        }
        O::CampaignExtension => {
            output.extend_from_slice(&wstr::narrow::bytes(addr_of!(gobj::gCampaignExtension) as usize));
            0
        }
        O::ScenarioPrefix => {
            output.extend_from_slice(&wstr::bytes(addr_of!(gobj::gU52A280) as usize));
            0
        }
        O::ResourceString(id) => {
            wstr::resource(p, id as i32 as i64);
            0
        }
        O::Sprintf(format, first, second) => {
            let fmt = wstr::bytes(format);
            let out = format_two_s(&fmt, first.to_bytes(), second.to_bytes());
            wstr::assign(p, &out);
            0
        }
        O::SpecNew => fs_direct::spec_new() as i64,
        O::SpecSetStartupVolume => {
            fs_direct::set_volume_startup(p as *mut EeFsSpec);
            0
        }
        O::SpecSetDirectory(value) => {
            CppFile(p as *mut _).as_file_mut().as_spec_mut().directory.assign_bytes(value.to_bytes());
            0
        }
        O::SpecSetFile(value) => {
            CppFile(p as *mut _).as_file_mut().as_spec_mut().file.assign_bytes(value.to_bytes());
            0
        }
        O::SpecCreate => CppFile(p as *mut _).create() as i64,
        O::SpecOpenWrite => CppFile(p as *mut _).open(2) as i64,
        O::SpecClose => CppFile(p as *mut _).close() as i64,
        O::SpecCopy(value) => CppFile(p as *mut _).as_file_mut().copy(value, false, false) as i64,
        O::SpecPathText => {
            let file = CppFile(p as *mut _);
            let s = file.as_file().as_spec();
            let mut full = s.volume.bytes().to_vec();
            full.extend_from_slice(s.directory.bytes());
            full.extend_from_slice(s.file.bytes());
            output.extend_from_slice(&full);
            0
        }
        O::ArchiveStatus(name, archived) => {
            let name = OwnedUString::from_bytes(name.to_bytes());
            with_data_path(|path| path.archive_status(&name, archived));
            0
        }
        O::BuiltInName(index) => {
            let ptrs: [usize; 5] = [
                addr_of!(gobj::gCampaignAOCRoman) as usize,
                addr_of!(gobj::gCampaignAOCPacific) as usize,
                addr_of!(gobj::gCampaignAOCAsian) as usize,
                addr_of!(gobj::gCampaignEEDemo) as usize,
                addr_of!(gobj::gCampaignEELearning) as usize,
            ];
            output.extend_from_slice(&wstr::bytes(ptrs[index]));
            0
        }
        O::BuiltInChecksum(index) => {
            let vals: [i32; 5] = [
                g::get!(gAOCRomanChecksum),
                g::get!(gAOCPacificChecksum),
                g::get!(gAOCAsianChecksum),
                g::get!(gEEDemoChecksum),
                g::get!(gEELearningChecksum),
            ];
            vals[index] as i64
        }
    }
}
