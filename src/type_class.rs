//! Type classes: what kind of hardware thing a value of a type is.
//!
//! See `docs/type_classes.md`. Ops that compute with, reinterpret or store
//! values ask [`is_data`], so clocks, resets, memory handles and references
//! cannot be laundered into ordinary data (audit findings H5, H8, H12).

use pliron::{
    builtin::types::IntegerType,
    context::Context,
    derive::{type_interface, type_interface_impl},
    location::Located,
    operation::Operation,
    printable::Printable,
    result::Result,
    r#type::{Type, TypeHandle, Typed, type_cast},
    verify_err,
};

/// The kind of hardware object a value of a type denotes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeClass {
    /// A fixed-width value that logic may compute with, reinterpret or store.
    Data,
    /// A clock net.
    Clock,
    /// A reset net.
    Reset,
    /// A handle to a storage resource with identity, such as a memory.
    Storage,
    /// A reference to a net rather than its value, such as an `inout` port.
    Reference,
}

impl TypeClass {
    /// Lower-case name, for diagnostics.
    pub fn name(self) -> &'static str {
        match self {
            Self::Data => "data",
            Self::Clock => "clock",
            Self::Reset => "reset",
            Self::Storage => "storage",
            Self::Reference => "reference",
        }
    }
}

/// Types that can say which [`TypeClass`] their values belong to.
#[type_interface]
pub trait TypeClassInterface {
    /// The class of values of this type. Aggregates derive it from their
    /// elements, which is why `ctx` is needed.
    fn type_class(&self, ctx: &Context) -> TypeClass;

    fn verify(_ty: &dyn Type, _ctx: &Context) -> Result<()>
    where
        Self: Sized,
    {
        Ok(())
    }
}

#[type_interface_impl]
impl TypeClassInterface for IntegerType {
    fn type_class(&self, _ctx: &Context) -> TypeClass {
        TypeClass::Data
    }
}

/// The class of `ty`, or `None` if its type does not implement
/// [`TypeClassInterface`]. Callers must treat `None` as "not data".
pub fn class_of(ctx: &Context, ty: TypeHandle) -> Option<TypeClass> {
    let ty_ref = ty.deref(ctx);
    type_cast::<dyn TypeClassInterface>(&*ty_ref).map(|class| class.type_class(ctx))
}

/// Whether values of `ty` are data.
pub fn is_data(ctx: &Context, ty: TypeHandle) -> bool {
    class_of(ctx, ty) == Some(TypeClass::Data)
}

/// The class of every type in `types` that is not data, combined: data if
/// they all are, otherwise the class of the first one that is not (or
/// `None` if that one has no class). Used by aggregate types.
pub fn combined_class(
    ctx: &Context,
    types: impl IntoIterator<Item = TypeHandle>,
) -> Option<TypeClass> {
    for ty in types {
        match class_of(ctx, ty) {
            Some(TypeClass::Data) => {}
            other => return other,
        }
    }
    Some(TypeClass::Data)
}

/// Fail unless `ty` is data. `what` names the operand or result in the error.
pub fn verify_data(op: &Operation, ctx: &Context, ty: TypeHandle, what: &str) -> Result<()> {
    match class_of(ctx, ty) {
        Some(TypeClass::Data) => Ok(()),
        Some(class) => verify_err!(
            op.loc(),
            "{} must be a data type, found {} type {}",
            what,
            class.name(),
            ty.disp(ctx)
        ),
        None => verify_err!(
            op.loc(),
            "{} must be a data type, found {}, which has no type class",
            what,
            ty.disp(ctx)
        ),
    }
}

/// Fail unless every operand and result of `op` is data. `name` is the op
/// name used in the error.
pub fn verify_all_data(op: &Operation, ctx: &Context, name: &str) -> Result<()> {
    for (i, opd) in op.operands().enumerate() {
        verify_data(op, ctx, opd.get_type(ctx), &format!("{name} operand {i}"))?;
    }
    for i in 0..op.get_num_results() {
        verify_data(
            op,
            ctx,
            op.get_result(i).get_type(ctx),
            &format!("{name} result {i}"),
        )?;
    }
    Ok(())
}
