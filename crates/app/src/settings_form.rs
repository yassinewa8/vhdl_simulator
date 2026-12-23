//! What the testbench settings dialog holds while it's open: the text in
//! its fields, and turning that back into settings. No egui here; the
//! dialog itself is in `settings_dialog.rs`.

use project::{Generic, TestbenchConfig};
use studio_core::SimTime;

/// One generic's row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GenericField {
    pub name: String,
    /// `None` if the entity doesn't declare it (a typo in project.toml, or
    /// it was renamed), so nvc would refuse it.
    pub declared: Option<Generic>,
    /// Empty means: use the default.
    pub value: String,
}

#[derive(Debug, Clone)]
pub struct SettingsForm {
    before: TestbenchConfig,
    pub generics: Vec<GenericField>,
    pub stop_time: String,
    pub record_waves: bool,
    /// The largest arrays to record, as a number of elements.
    pub array_limit: String,
    pub elaborate_options: String,
    pub run_options: String,
    /// Why saving failed, if it did.
    pub save_error: Option<String>,
}

impl SettingsForm {
    /// `declared` are the generics in the testbench's source.
    pub fn new(settings: &TestbenchConfig, declared: Vec<Generic>) -> SettingsForm {
        let mut fields: Vec<GenericField> = declared
            .into_iter()
            .map(|generic| GenericField {
                name: generic.name.clone(),
                declared: Some(generic),
                value: String::new(),
            })
            .collect();
        for (name, value) in &settings.generics {
            match fields.iter_mut().find(|field| field.name.eq_ignore_ascii_case(name)) {
                Some(field) => {
                    // Keep the spelling used in the project file.
                    field.name = name.clone();
                    field.value = value.clone();
                }
                None => fields.push(GenericField {
                    name: name.clone(),
                    declared: None,
                    value: value.clone(),
                }),
            }
        }
        SettingsForm {
            generics: fields,
            stop_time: settings.stop_time.map(|time| time.to_string()).unwrap_or_default(),
            record_waves: settings.waves,
            array_limit: settings.wave_arrays.to_string(),
            elaborate_options: join_options(&settings.elaborate_args),
            run_options: join_options(&settings.run_args),
            before: settings.clone(),
            save_error: None,
        }
    }

    pub fn testbench_name(&self) -> &str {
        self.before.display_name()
    }

    /// The settings as filled in, or what's wrong with them.
    pub fn settings(&self) -> Result<TestbenchConfig, String> {
        let mut settings = self.before.clone();
        settings.stop_time = parse_stop_time(&self.stop_time)?;
        settings.waves = self.record_waves;
        settings.wave_arrays = parse_array_limit(&self.array_limit)?;
        settings.generics.clear();
        for field in &self.generics {
            let value = field.value.trim();
            // An empty text in the project file is a value too; only
            // clearing the field here means "use the default".
            let was_empty = self.before.generics.get(&field.name).is_some_and(String::is_empty);
            if !value.is_empty() || was_empty {
                settings.generics.insert(field.name.clone(), value.to_string());
            }
        }
        settings.elaborate_args = changed_options(&self.elaborate_options, &self.before.elaborate_args)?;
        settings.run_args = changed_options(&self.run_options, &self.before.run_args)?;
        Ok(settings)
    }
}

/// Empty means the default, like the other fields.
fn parse_array_limit(text: &str) -> Result<u32, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(nvc::DEFAULT_ARRAY_LIMIT);
    }
    text.parse().map_err(|_| format!("'{text}' isn't a number of array elements. Use a whole number, or 0 for no arrays"))
}

fn parse_stop_time(text: &str) -> Result<Option<SimTime>, String> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(None);
    }
    match SimTime::parse(&text.to_ascii_lowercase()) {
        Some(SimTime::ZERO) => Err("The stop time must be more than 0".to_string()),
        Some(time) => Ok(Some(time)),
        None => Err(format!("'{text}' isn't a time. Use a whole number and a unit, such as 10 us or 1500 ns")),
    }
}

/// The options typed in `text`; exactly `before` if it wasn't edited.
fn changed_options(text: &str, before: &[String]) -> Result<Vec<String>, String> {
    if text == join_options(before) { Ok(before.to_vec()) } else { split_options(text) }
}

/// Options as one line of text, with quotes round those containing spaces.
fn join_options(options: &[String]) -> String {
    let quoted = options.iter().map(|option| {
        if option.is_empty() || option.contains(char::is_whitespace) { format!("\"{option}\"") } else { option.clone() }
    });
    quoted.collect::<Vec<_>>().join(" ")
}

/// Splits at spaces, except inside double quotes.
fn split_options(text: &str) -> Result<Vec<String>, String> {
    let mut options = Vec::new();
    let mut current: Option<String> = None;
    let mut quoted = false;
    for c in text.chars() {
        if c == '"' {
            quoted = !quoted;
            current.get_or_insert_default();
        } else if c.is_whitespace() && !quoted {
            options.extend(current.take());
        } else {
            current.get_or_insert_default().push(c);
        }
    }
    if quoted {
        return Err("The nvc options have a \" without a second one".to_string());
    }
    options.extend(current);
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn declared() -> Vec<Generic> {
        project::entity_generics("entity a_tb is generic (WIDTH : integer := 8; NAME : string := \"x\"); end;", "a_tb")
    }

    fn settings() -> TestbenchConfig {
        let mut settings = TestbenchConfig::new("a_tb");
        settings.stop_time = SimTime::parse("10 us");
        settings.generics.insert("width".to_string(), "16".to_string());
        settings.generics.insert("OLD".to_string(), "1".to_string());
        settings.run_args = vec!["--trace".to_string(), "--x=a b".to_string()];
        settings
    }

    #[test]
    fn lists_declared_generics_then_unknown_ones() {
        let form = SettingsForm::new(&settings(), declared());
        let rows: Vec<_> = form.generics.iter().map(|g| (g.name.as_str(), g.value.as_str(), g.declared.is_some())).collect();
        assert_eq!(rows, [("width", "16", true), ("NAME", "", true), ("OLD", "1", false)]);
        assert_eq!(form.stop_time, "10 us");
        assert_eq!(form.run_options, "--trace \"--x=a b\"");
        assert_eq!(form.settings(), Ok(settings()), "nothing edited, nothing changed");
    }

    #[test]
    fn edits_become_settings() {
        let mut form = SettingsForm::new(&settings(), declared());
        form.generics[0].value = " 32 ".to_string();
        form.generics[2].value.clear();
        form.stop_time = "2 MS".to_string();
        form.record_waves = false;
        form.run_options = "--stats  \"--y=c d\"".to_string();
        let new = form.settings().unwrap();
        assert_eq!(new.generics.into_iter().collect::<Vec<_>>(), [("width".to_string(), "32".to_string())]);
        assert_eq!(new.stop_time, SimTime::parse("2 ms"));
        assert!(!new.waves);
        assert_eq!(new.wave_arrays, 1024, "not changed");
        form.array_limit = " 4096 ".to_string();
        assert_eq!(form.settings().unwrap().wave_arrays, 4096);
        form.array_limit.clear();
        assert_eq!(form.settings().unwrap().wave_arrays, 1024, "the default");
        form.array_limit = "lots".to_string();
        assert!(form.settings().unwrap_err().contains("'lots'"));
        assert_eq!(new.run_args, ["--stats", "--y=c d"]);
    }

    #[test]
    fn mistakes_are_explained() {
        let mut form = SettingsForm::new(&settings(), declared());
        for (text, problem) in [("soon", "isn't a time"), ("1.5 ns", "isn't a time"), ("0 ns", "more than 0")] {
            form.stop_time = text.to_string();
            let error = form.settings().unwrap_err();
            assert!(error.contains(problem), "{error}");
        }
        form.stop_time = "  ".to_string();
        assert_eq!(form.settings().unwrap().stop_time, None);
        form.run_options = "\"--open".to_string();
        assert!(form.settings().is_err());
    }
}
