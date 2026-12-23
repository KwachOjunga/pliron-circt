//! Identifiers of a Verilog netlist.

use std::collections::HashSet;

use pliron::{location::Location, result::Result, verify_err};

/// The reserved words of IEEE 1800-2017, Annex B, which has all those of
/// Verilog as well.
const KEYWORDS: &str = "
accept_on alias always always_comb always_ff always_latch and assert assign assume automatic
before begin bind bins binsof bit break buf bufif0 bufif1 byte
case casex casez cell chandle checker class clocking cmos config const constraint context
continue cover covergroup coverpoint cross
deassign default defparam design disable dist do
edge else end endcase endchecker endclass endclocking endconfig endfunction endgenerate endgroup
endinterface endmodule endpackage endprimitive endprogram endproperty endspecify endsequence
endtable endtask enum event eventually expect export extends extern
final first_match for force foreach forever fork forkjoin function
generate genvar global
highz0 highz1
if iff ifnone ignore_bins illegal_bins implements implies import incdir include initial inout
input inside instance int integer interconnect interface intersect
join join_any join_none
large let liblist library local localparam logic longint
macromodule matches medium modport module
nand negedge nettype new nexttime nmos nor noshowcancelled not notif0 notif1 null
or output
package packed parameter pmos posedge primitive priority program property protected pull0 pull1
pulldown pullup pulsestyle_ondetect pulsestyle_onevent pure
rand randc randcase randsequence rcmos real realtime ref reg reject_on release repeat restrict
return rnmos rpmos rtran rtranif0 rtranif1
s_always s_eventually s_nexttime s_until s_until_with scalared sequence shortint shortreal
showcancelled signed small soft solve specify specparam static string strong strong0 strong1
struct super supply0 supply1 sync_accept_on sync_reject_on
table tagged task this throughout time timeprecision timeunit tran tranif0 tranif1 tri tri0 tri1
triand trior trireg type typedef
union unique unique0 unsigned until until_with untyped use uwire
var vectored virtual void
wait wait_order wand weak weak0 weak1 while wildcard wire with within wor
xnor xor";

/// `name` as an identifier in Verilog.
///
/// A name that is not a plain identifier, or is a reserved word, is escaped:
/// `\u[0] `, where the space is what ends it. So no name can end early and
/// become part of the netlist. A name that even this cannot hold, because
/// it has a space or a character outside of printable ASCII, is an error.
pub(super) fn identifier(name: &str, loc: &Location) -> Result<String> {
    let first = |c: char| c.is_ascii_alphabetic() || c == '_';
    let plain = name.starts_with(first)
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$');
    if plain && !KEYWORDS.split_whitespace().any(|k| k == name) {
        return Ok(name.to_string());
    }
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_graphic()) {
        return verify_err!(
            loc.clone(),
            "the name {:?} cannot be written in Verilog, not even escaped",
            name
        );
    }
    Ok(format!("\\{name} "))
}

/// The names in one module, where ports, instances and nets share one space.
#[derive(Default)]
pub(super) struct Scope {
    taken: HashSet<String>,
}

impl Scope {
    /// Take exactly `name`. Returns whether it was free.
    pub fn take(&mut self, name: &str) -> bool {
        self.taken.insert(name.to_string())
    }

    /// Take `name`, or if that is not free, `name` with a number.
    pub fn take_like(&mut self, name: &str) -> String {
        let mut new = name.to_string();
        let mut number = 1usize;
        while !self.take(&new) {
            new = format!("{name}_{number}");
            number = number.saturating_add(1);
        }
        new
    }

    /// Take the first free name of `n0`, `n1` and so on, from `next`.
    pub fn take_numbered(&mut self, next: &mut usize) -> String {
        loop {
            let name = format!("n{next}");
            *next = next.saturating_add(1);
            if self.take(&name) {
                return name;
            }
        }
    }
}
