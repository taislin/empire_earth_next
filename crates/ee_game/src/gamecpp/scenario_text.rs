//! Scenario localization and text stream ownership at the editor boundary.
use crate::screens::panel_groups::{c_printf, PrintArg};
use ee_sim::scenario::text_file::{ErrorArgs, FormatError};

pub(crate) struct Language;

impl FormatError for Language {
    fn format(resource: u16, args: ErrorArgs<'_>) -> Vec<u8> {
        let mut fmt = ee_base::util::strings::resource_string_for_get(resource).unwrap_or_else(|| {
            ee_base::error::ee_error_record_native(1814);
            Vec::new()
        });
        if let Some(pos) = fmt.iter().position(|&b| b == 0) {
            fmt.truncate(pos);
        }
        let args = match args {
            ErrorArgs::Id(id, line) => [PrintArg::Number(i64::from(id)), PrintArg::Text(line)],
            ErrorArgs::Name(line, name) => [PrintArg::Text(line), PrintArg::Text(name)],
        };
        c_printf(&fmt, &args)
    }
}
