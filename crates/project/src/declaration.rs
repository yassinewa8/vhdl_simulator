//! "Go to declaration": from a signal's path in a waveform, such as
//! `top_tb.dut.doubled`, to the source line that declares it.
//!
//! The path is followed down the design hierarchy (`top_tb`, then the
//! instance `dut`, which is entity `top`), then the files defining that
//! entity and its architectures are searched for a declaration of the
//! name: a port, generic, signal, constant or variable. It reads text
//! rather than parsing VHDL, like the scanner, so it's a good guess rather
//! than a guarantee, but it finds ordinary declarations.

use std::path::PathBuf;

use crate::build::{BuildPlan, Project};
use crate::hierarchy::{HierarchyNode, design_hierarchy};
use crate::scanner::UnitKind;

/// Where something is declared: a project file and a line (from 1).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Declaration {
    /// As in the build plan: relative to the project folder.
    pub file: PathBuf,
    pub line: usize,
}

/// Finds where the signal at `path` (dotted, as in a waveform) is
/// declared, or `None` if it isn't in the project's files.
pub fn find_declaration(project: &Project, plan: &BuildPlan, path: &str) -> Option<Declaration> {
    let parts: Vec<String> = path.split('.').map(clean_name).collect();
    let (name, scopes) = parts.split_last()?;
    let (top, instances) = scopes.split_first()?;
    let tree = design_hierarchy(plan, top)?;
    let entity = follow(&tree, instances);
    let library = &entity.found.as_ref()?.0;

    // The entity's own file first (ports, generics), then its
    // architectures (signals, constants).
    let mut files: Vec<&PathBuf> = Vec::new();
    for kind_is_entity in [true, false] {
        for file in plan.files.iter().filter(|file| file.source.library.eq_ignore_ascii_case(library)) {
            let defines = file.units.iter().any(|unit| match &unit.kind {
                UnitKind::Entity => kind_is_entity && unit.name == entity.entity,
                UnitKind::Architecture { entity: of } => !kind_is_entity && *of == entity.entity,
                _ => false,
            });
            if defines && !files.contains(&&file.source.path) {
                files.push(&file.source.path);
            }
        }
    }
    files.into_iter().find_map(|file| {
        let text = std::fs::read(project.root.join(file)).ok()?;
        let line = declaration_line(&String::from_utf8_lossy(&text), name)?;
        Some(Declaration { file: file.clone(), line })
    })
}

/// Follows instance labels down from `node`. Names that aren't instances
/// (generate blocks, processes) are stepped over: they're part of the
/// same architecture.
fn follow<'a>(node: &'a HierarchyNode, labels: &[String]) -> &'a HierarchyNode {
    let mut node = node;
    for label in labels {
        if let Some(child) = node.children.iter().find(|child| child.label == *label) {
            node = child;
        }
    }
    node
}

/// A name from a waveform path, lower case and without an index such as
/// `(3)` or `[7:0]` (an element of a bus is declared with the bus).
fn clean_name(part: &str) -> String {
    let end = part.find(['(', '[']).unwrap_or(part.len());
    part[..end].trim().to_lowercase()
}

/// The first line (from 1) that declares `name`: the name, maybe followed
/// by more names (`a, b, c`), then a single `:` (not `:=`).
fn declaration_line(text: &str, name: &str) -> Option<usize> {
    text.lines().position(|line| declares(line, name)).map(|index| index + 1)
}

fn declares(line: &str, name: &str) -> bool {
    // Comments don't count.
    let code = line.split("--").next().unwrap_or("").to_lowercase();
    let bytes = code.as_bytes();
    let mut search_from = 0;
    while let Some(found) = code[search_from..].find(name) {
        let start = search_from + found;
        let end = start + name.len();
        search_from = end;
        let before_ok = start == 0 || !is_word_byte(bytes[start - 1]);
        let after_ok = end == bytes.len() || !is_word_byte(bytes[end]);
        if before_ok && after_ok && colon_follows_names(&code[end..]) {
            return true;
        }
    }
    false
}

/// True if `rest` is `, other, names :` or just `:`, where the colon
/// isn't the start of `:=`.
fn colon_follows_names(rest: &str) -> bool {
    let mut rest = rest.trim_start();
    while let Some(after_comma) = rest.strip_prefix(',') {
        let after_comma = after_comma.trim_start();
        let word_end = after_comma.find(|c: char| !(c.is_ascii_alphanumeric() || c == '_')).unwrap_or(after_comma.len());
        if word_end == 0 {
            return false;
        }
        rest = after_comma[word_end..].trim_start();
    }
    rest.starts_with(':') && !rest.starts_with(":=")
}

fn is_word_byte(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::build::plan_build;
    use crate::test_support::TempDir;

    #[test]
    fn declarations_are_recognised() {
        assert!(declares("    signal doubled : integer;", "doubled"));
        assert!(declares("  port (x : in integer; y : out integer);", "y"));
        assert!(declares("signal a, B, c : std_logic;", "b"));
        assert!(declares("  constant WIDTH: natural := 8;", "width"));
        assert!(!declares("    y <= doubled + 1;", "doubled"), "a use, not a declaration");
        assert!(!declares("    x := doubled;", "x"), "an assignment");
        assert!(!declares("  -- signal doubled : integer;", "doubled"), "a comment");
        assert!(!declares("signal doubled_x : integer;", "doubled"), "a longer name");
        assert!(!declares("u_add : adder port map (a => doubled);", "doubled"));
        assert_eq!(clean_name("Data[7:0]"), "data");
        assert_eq!(clean_name("data(3)"), "data");
    }

    #[test]
    fn follows_the_path_to_the_right_file_and_line() {
        let dir = TempDir::new("declaration_follows_the_path");
        dir.write(
            "project.toml",
            "[project]\nname = \"demo\"\n[[library]]\nname = \"work\"\nfiles = [\"src/*.vhd\"]\n",
        );
        dir.write(
            "src/top_tb.vhd",
            "entity top_tb is end;\narchitecture tb of top_tb is\n  signal x, y : integer;\nbegin\n  dut : entity work.top port map (x => x, y => y);\nend;\n",
        );
        dir.write("src/top.vhd", "entity top is\n  port (x : in integer;\n        y : out integer);\nend;\n");
        dir.write(
            "src/top_rtl.vhd",
            "architecture rtl of top is\n  -- signal doubled : real;  (old)\n  signal doubled : integer;\nbegin\n  g : for i in 0 to 1 generate\n  end generate;\nend;\n",
        );
        let project = Project::load(dir.path()).unwrap();
        let plan = plan_build(&project, "1.23.0", false).unwrap();
        let find = |path: &str| find_declaration(&project, &plan, path);

        let at = |file: &str, line: usize| Some(Declaration { file: PathBuf::from(file), line });
        assert_eq!(find("top_tb.x"), at("src/top_tb.vhd", 3));
        assert_eq!(find("top_tb.dut.y"), at("src/top.vhd", 3), "a port, in the entity's file");
        assert_eq!(find("TOP_TB.DUT.doubled"), at("src/top_rtl.vhd", 3), "a signal, in the architecture");
        assert_eq!(find("top_tb.dut.g(0).doubled"), at("src/top_rtl.vhd", 3), "through a generate");
        assert_eq!(find("top_tb.dut.x(3)"), at("src/top.vhd", 2), "a bit of a bus");
        assert_eq!(find("top_tb.dut.nothing"), None);
        assert_eq!(find("other_tb.x"), None);
    }
}
