//! What a library says about a cell: its pins, its class and, for a flop, how
//! its state behaves.

use pliron::{
    builtin::{
        attributes::StringAttr,
        types::{IntegerType, Signedness},
    },
    context::Context,
    derive::{format, pliron_attr},
    identifier::Identifier,
    r#type::TypeHandle,
};

use crate::seq::{ClockType, ResetType};

/// Which way a signal passes through a pin.
#[format]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PinDirection {
    Input,
    Output,
    /// Only for supply pins, and for the pads of macros.
    Inout,
}

/// What a pin is for. It decides the type of the net on the pin.
#[format]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PinKind {
    Data,
    /// The clock of a flop or a clock gate, or the gate of a latch.
    Clock,
    /// Forces the state to 0, without a clock edge.
    AsyncReset,
    /// Forces the state to 1, without a clock edge.
    AsyncSet,
    ScanIn,
    ScanEnable,
    Power,
    Ground,
}

impl PinKind {
    /// Whether the pin is a supply, which place and route connects. An
    /// instance has no net for it.
    pub fn is_supply(self) -> bool {
        matches!(self, PinKind::Power | PinKind::Ground)
    }

    /// The type of the net on a pin of this kind.
    pub fn net_type(self, ctx: &Context) -> TypeHandle {
        match self {
            PinKind::Clock => ClockType::get(ctx).into(),
            PinKind::AsyncReset | PinKind::AsyncSet => ResetType::get(ctx).into(),
            _ => IntegerType::get(ctx, 1, Signedness::Signless).into(),
        }
    }
}

/// A pin of a cell.
#[format("$name `(` $direction `,` $kind `)`")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Pin {
    pub name: StringAttr,
    pub direction: PinDirection,
    pub kind: PinKind,
}

impl Pin {
    pub fn new(name: &str, direction: PinDirection, kind: PinKind) -> Self {
        Pin {
            name: name.to_string().into(),
            direction,
            kind,
        }
    }

    /// An input for data.
    pub fn input(name: &str) -> Self {
        Self::new(name, PinDirection::Input, PinKind::Data)
    }

    /// An output for data.
    pub fn output(name: &str) -> Self {
        Self::new(name, PinDirection::Output, PinKind::Data)
    }
}

/// The pins of a cell, in the order of the library.
#[pliron_attr(
    name = "netlist.pins",
    format = "`[` vec($0, CharSpace(`,`)) `]`",
    verifier = "succ"
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PinsAttr(pub Vec<Pin>);

/// What kind of part a cell is.
#[pliron_attr(name = "netlist.cell_class", format, verifier = "succ")]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CellClass {
    /// Each output is a function of the inputs.
    Combinational,
    /// The output is the input. On a clock net it keeps the net a clock.
    Buffer,
    /// Each output is a constant.
    Tie,
    /// One bit of state that changes at a clock edge.
    Flop,
    /// One bit of state that follows the input while the gate is active.
    Latch,
    /// Lets a clock through while it is enabled.
    ClockGate,
    /// A block whose contents are not known here, such as an SRAM.
    Macro,
    /// Fill, tap, decoupling and antenna cells, which compute nothing.
    PhysicalOnly,
}

impl CellClass {
    /// Whether the definition of such a cell says what it computes.
    pub fn has_function(self) -> bool {
        matches!(
            self,
            CellClass::Combinational | CellClass::Buffer | CellClass::Tie | CellClass::Flop
        )
    }
}

/// The edge at which a flop takes its next state.
#[format]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ClockEdge {
    Rising,
    Falling,
}

/// The level at which a pin has its effect.
#[format]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ActiveLevel {
    High,
    Low,
}

/// A pin that sets the state without a clock edge.
#[format("$pin `:` $active")]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct AsyncPin {
    pub pin: StringAttr,
    pub active: ActiveLevel,
}

/// What an output pin of a flop shows.
#[format]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FlopOutput {
    /// The state (Q).
    State,
    /// The inverse of the state (QN).
    Inverse,
}

/// How the state of a flop behaves. Its next state is the function of the
/// cell.
///
/// While both `clear` and `preset` are active, the state is not defined.
#[pliron_attr(
    name = "netlist.flop",
    format = "`<` $edge `,` `clear` `(` opt($clear) `)` `,` `preset` `(` opt($preset) `)` `,` `outputs` `(` vec($outputs, CharSpace(`,`)) `)` `>`",
    verifier = "succ"
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct FlopAttr {
    pub edge: ClockEdge,
    /// The pin that forces the state to 0.
    pub clear: Option<AsyncPin>,
    /// The pin that forces the state to 1.
    pub preset: Option<AsyncPin>,
    /// One for each output pin, in their order.
    pub outputs: Vec<FlopOutput>,
}

/// A reference to a cell of a library: `@library::@cell`.
#[pliron_attr(
    name = "netlist.cell_ref",
    format = "`@` $library `::` `@` $cell",
    verifier = "succ"
)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct CellRefAttr {
    pub library: Identifier,
    pub cell: Identifier,
}
