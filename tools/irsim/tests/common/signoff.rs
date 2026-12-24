//! Gate G4: the checks of a finished layout. `layout.rs` explains them.
//!
//! The input is only what ORFS leaves: the GDSII, and the database that it came from.
//! Magic, Netgen and the KLayout deck run on it with the files of the PDK.

use super::flow::Flow;
use std::path::Path;

const MAGIC: &str = "magic -dnull -noconsole \
     -rcfile $PDK_ROOT/sky130A/libs.tech/magic/sky130A.magicrc";

/// One layout, in a directory of its own.
pub struct Signoff<'a> {
    pub flow: &'a Flow,
    pub dir: &'a Path,
    pub top: &'a str,
}

impl Signoff<'_> {
    fn write(&self, file: &str, text: &str) {
        std::fs::write(self.dir.join(file), text).expect("write the script");
    }

    fn read(&self, file: &str) -> String {
        std::fs::read_to_string(self.dir.join(file)).expect("a result")
    }

    /// Run a script of Magic. It must get to its end, because Magic exits with 0 also
    /// after an error.
    fn magic(&self, name: &str, script: &str) -> String {
        let script = format!("{script}\nputs \"== end\"\nquit -noprompt\n");
        self.write(&format!("{name}.tcl"), &script);
        let text = self
            .flow
            .run(self.dir, &format!("{MAGIC} {name}.tcl < /dev/null 2>&1"));
        assert!(text.contains("== end"), "{name} stopped early:\n{text}");
        text
    }

    /// The commands that load the GDSII file. They stop if there is no layout in it:
    /// Magic would go on with an empty cell, which has no errors.
    fn load(&self, gds: &str) -> String {
        let top = self.top;
        format!(
            "drc off\ngds read {gds}\nload {top}\n\
             if {{[llength [cellname list children {top}]] == 0}} {{quit -noprompt}}\n\
             select top cell\n"
        )
    }

    /// The number of errors of the design rules that Magic finds in `gds`, after `change`.
    pub fn magic_drc(&self, gds: &str, change: &str) -> usize {
        let load = self.load(gds);
        let text = self.magic(
            "drc",
            &format!(
                "{load}{change}\nselect top cell\ndrc style drc(full)\ndrc euclidean on\n\
                 drc on\ndrc check\ndrc catchup\n\
                 puts \"errors: [drc list count total].\"\nputs [drc listall why]"
            ),
        );
        let count = after(&text, "errors: ");
        if count != 0 {
            println!("{}", text.split("errors: ").nth(1).unwrap_or_default());
        }
        count
    }

    /// The same with the deck of KLayout, which has other rules, such as the grid.
    pub fn klayout_drc(&self, gds: &str) -> usize {
        let text = self.flow.run(
            self.dir,
            &format!(
                "python3 $FLOW_HOME/util/klayout_drc.py \
                 --deck=$FLOW_HOME/platforms/sky130hd/drc/sky130hd_drc.py \
                 --in-gds={gds} --report-file=drc.lyrdb 2>&1"
            ),
        );
        let count = after(&text, "Total violations: ");
        assert_eq!(self.read("drc.lyrdb").matches("<value>").count(), count);
        count
    }
}

/// The number that follows `label` in `text`.
fn after(text: &str, label: &str) -> usize {
    let (_, rest) = text
        .split_once(label)
        .unwrap_or_else(|| panic!("no '{label}' in:\n{text}"));
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().expect("a number")
}
