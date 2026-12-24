//! Gate G4: the checks of a finished layout. `layout.rs` explains them.
//!
//! The input is only what ORFS leaves: the GDSII, and the database that it came from.
//! Magic, Netgen and the KLayout deck run on it with the files of the PDK.

use super::flow::Flow;
use std::collections::BTreeSet;
use std::path::Path;

/// The most of its area that a layer may cover, in percent, from `check_density.py` of
/// the PDK. There is a least too, but metal can be added later, and not removed.
pub const MOST: [(&str, f64); 7] = [
    ("fom_all", 57.0),
    ("li_all", 60.0),
    ("m1_all", 60.0),
    ("m2_all", 60.0),
    ("m3_all", 60.0),
    ("m4_all", 60.0),
    ("m5_all", 76.0),
];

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
        self.write(&format!("{name}.log"), &text);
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

    /// Write `lvs.v`, the netlist of the layout with its power, and `layout.spice`, the
    /// transistors and wires that are drawn in `gds`. Return what Magic says about
    /// antennas: gates with too much metal for their size.
    pub fn extract(&self, gds: &str, odb: &str) -> String {
        self.write(
            "netlist.tcl",
            &format!("read_db {odb}\nwrite_verilog -include_pwr_gnd lvs.v\n"),
        );
        self.flow
            .run(self.dir, "openroad -no_splash -exit netlist.tcl 2>&1");
        let load = self.load(gds);
        // Without `no all` it also computes the capacitance of each wire.
        self.magic(
            "extract",
            &format!(
                "{load}extract do local\nextract no all\nextract all\n\
                 ext2spice lvs\next2spice -o layout.spice\n{ANTENNAS}"
            ),
        )
        .antennas()
    }

    /// The number of nets in `odb` with too much via or metal for their gates, as OpenROAD
    /// counts it from the rules in the LEF, after `change`.
    pub fn via_antennas(&self, odb: &str, change: &str) -> usize {
        let script = format!("read_db {odb}\n{change}\ncheck_antennas\n");
        self.write("vias.tcl", &script);
        let command = "openroad -no_splash -exit vias.tcl 2>&1";
        let text = self.flow.run(self.dir, command);
        let (_, found) = text.split_once("[INFO ANT-0002] Found ").expect("a count");
        let count = found.split(' ').next().expect("a count");
        count.parse().expect("a number")
    }

    /// The check of `extract` for a gate of 0.15 by 0.42 um with a plate of metal 1 of 59 um.
    pub fn antenna_of_a_plate(&self) -> String {
        let shapes = [
            ("0um 0um 2um 0.42um", "ndiffusion"),
            ("0.8um -0.3um 0.95um 0.9um", "poly"),
            ("0.7um 0.7um 1.05um 1.05um", "polycont"),
            ("0.6um 0.6um 1.15um 1.15um", "locali"),
            ("0.75um 0.75um 0.98um 0.98um", "viali"),
            ("0.6um 0.6um 60um 60um", "metal1"),
        ];
        let shapes: String = shapes
            .iter()
            .map(|(area, layer)| format!("box {area}\npaint {layer}\n"))
            .collect();
        self.magic(
            "plate",
            &format!(
                "drc off\nload plate\n{shapes}save plate\nselect top cell\n\
                 extract do local\nextract no all\nextract all\n{ANTENNAS}"
            ),
        )
        .antennas()
    }

    /// The layers that cover more of the area than they may.
    pub fn too_dense(&self, gds: &str, limits: &[(&str, f64)]) -> Vec<String> {
        let load = self.load(gds);
        let layers: String = limits
            .iter()
            .map(|(layer, _)| format!("puts \"== {layer}\"\ncif cover {layer}\n"))
            .collect();
        let text = self.magic("density", &format!("{load}cif ostyle density\n{layers}"));
        let covers = |layer: &str| -> f64 {
            let (_, rest) = text.split_once(&format!("== {layer}\n")).expect("a layer");
            let (_, rest) = rest.split_once("Coverage in cell = ").expect("a number");
            rest.split_once('%')
                .expect("%")
                .0
                .parse()
                .expect("a number")
        };
        let all: Vec<_> = limits
            .iter()
            .map(|&(l, most)| (l, covers(l), most))
            .collect();
        assert!(all.iter().all(|&(_, is, _)| is > 0.0), "{all:?}");
        all.iter()
            .filter(|(_, is, most)| is > most)
            .map(|(layer, is, most)| format!("{layer} covers {is}%, at most {most}%"))
            .collect()
    }

    /// Whether `layout.spice` has the circuit of `netlist`, down to the transistors.
    /// The report has the name of the netlist, with `.out`.
    pub fn lvs(&self, netlist: &str) -> bool {
        let top = self.top;
        let report = Path::new(netlist).with_extension("out");
        let report = report.display().to_string();
        self.write(
            "lvs.tcl",
            &format!(
                "set pdk $::env(PDK_ROOT)/sky130A
set layout [readnet spice layout.spice]
set cells [readnet spice $pdk/libs.ref/sky130_fd_sc_hd/spice/sky130_fd_sc_hd.spice]
readnet verilog {netlist} $cells
lvs \"$layout {top}\" \"$cells {top}\" $pdk/libs.tech/netgen/sky130A_setup.tcl {report}
quit
"
            ),
        );
        self.flow
            .run(self.dir, "netgen -batch source lvs.tcl < /dev/null 2>&1");
        let text = self.read(&report);
        let result = text.split("Final result:").nth(1).expect("a result").trim();
        let pins = format!("Device classes {top} and {top} are equivalent.");
        result.starts_with("Circuits match uniquely.") && text.contains(&pins)
    }
}

/// Magic finds violations, but only prints them with `debug`.
///
/// Those of a via, on the plane of a `contact`, are left out, because Magic counts them
/// wrongly: it divides a via into tiles where wires meet it, and adds the area of the whole
/// cut for each tile. (`antennaAccumFunc` in its source says so.) OpenROAD checks the vias.
const ANTENNAS: &str = "antennacheck debug\nantennacheck";

trait Antennas {
    fn antennas(&self) -> String;
}

impl Antennas for String {
    /// The violations of the wires.
    fn antennas(&self) -> String {
        let (_, check) = self.split_once("Running antenna checks.").expect("a check");
        let (found, _) = check.split_once("antennacheck finished.").expect("an end");
        let lines = found.lines().filter(|l| !l.contains("gates analyzed"));
        let lines = lines.collect::<Vec<_>>().join("\n");
        let all = lines.split("Cell: ").map(str::trim);
        let of_a_wire = |v: &&str| !v.is_empty() && !v.contains(" contact\n");
        all.filter(of_a_wire).collect::<Vec<_>>().join("\n")
    }
}

/// The instances of a netlist of OpenROAD, as cell, name and connected pins, without the
/// pins of the power, and without the cells that have no other pin.
pub fn instances(netlist: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for statement in netlist.split(';') {
        let words: Vec<&str> = statement.split_whitespace().collect();
        if !words.first().is_some_and(|w| w.starts_with("sky130_")) {
            continue;
        }
        let text = words.concat();
        let (_, pins) = text.split_once("(.").expect("pins");
        let power = ["VPWR(", "VGND(", "VPB(", "VNB("];
        let pins: Vec<&str> = pins
            .trim_end_matches(')')
            .split("),.")
            .filter(|pin| !power.iter().any(|p| pin.starts_with(p)))
            .collect();
        if !pins.is_empty() && !words[0].contains("__diode_") {
            found.insert(format!("{} {} {}", words[0], words[1], pins.join(" ")));
        }
    }
    found
}

/// The number that follows `label` in `text`.
fn after(text: &str, label: &str) -> usize {
    let (_, rest) = text
        .split_once(label)
        .unwrap_or_else(|| panic!("no '{label}' in:\n{text}"));
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().expect("a number")
}
