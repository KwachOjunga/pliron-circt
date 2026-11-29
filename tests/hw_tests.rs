use awint::bw;
use pliron::r#type::TypedHandle;
use pliron::{
    basic_block::BasicBlock,
    builtin::{
        attributes::IntegerAttr,
        op_interfaces::OneRegionInterface,
        types::{IntegerType, Signedness},
    },
    context::{Context, Ptr},
    identifier::Identifier,
    op::{Op, verify_op},
    printable::Printable,
    r#type::{TypeHandle, Typed},
    utils::apint::APInt,
};
use pliron_circt::hw::ModuleType;
use pliron_circt::{
    hw::{
        ArrayCreateOp, ArrayGetOp, ArrayInjectOp, ArrayType, BitcastOp, ConcatOp, ConstantOp,
        EnumType, EnumVariant, ExternModuleOp, HierPathOp, InoutType, InstanceOp, IntType,
        ModuleOp, OutputOp, ParamDeclOp, ParamValueOp, SliceOp, StructCreateOp, StructExplodeOp,
        StructExtractOp, StructField, StructInjectOp, StructType, TypeAliasType, UnionCreateOp,
        UnionExtractOp, UnionType, WireOp,
    },
    register_all,
};

/// A module signature with inputs `in0`, `in1`, ... of `types` and no outputs
/// (outputs are declared later with `declare_numbered_outputs`).
fn signature(ctx: &Context, types: Vec<TypeHandle>) -> TypedHandle<ModuleType> {
    let names: Vec<String> = (0..types.len()).map(|i| format!("in{i}")).collect();
    let ports: Vec<(&str, TypeHandle)> = names.iter().map(String::as_str).zip(types).collect();
    ModuleType::from_ports(ctx, &ports, &[]).unwrap()
}

fn int_attr(ctx: &mut Context, width: u32, val: u64) -> IntegerAttr {
    let ty = IntegerType::get(ctx, width, Signedness::Signless);
    IntegerAttr::new(ty, APInt::from_u64(val, bw(width as usize)))
}

fn create_test_module(ctx: &mut Context, name: &str) -> (ModuleOp, Ptr<BasicBlock>) {
    let mod_name = name.try_into().unwrap();
    let module = ModuleOp::new(ctx, mod_name, signature(ctx, vec![]));
    let body = module.get_body(ctx);
    (module, body)
}

#[test]
// Proves modules create graph regions with typed input ports and valid output wiring.
fn test_hw_module_creation_and_graph_region() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let i1: TypeHandle = IntegerType::get(&ctx, 1, Signedness::Signless).into();
    let i32: TypeHandle = IntegerType::get(&ctx, 32, Signedness::Signless).into();

    let module_name = "alu".try_into().unwrap();
    let module = {
        let sig = signature(&ctx, vec![i32, i32, i1]);
        ModuleOp::new(&mut ctx, module_name, sig)
    };

    // Check module properties
    assert_eq!(module.num_inputs(&ctx), 3);
    assert_eq!(module.get_input(&ctx, 0).get_type(&ctx), i32);
    assert_eq!(module.get_input(&ctx, 2).get_type(&ctx), i1);

    // Verify RegionKind is Graph and has_ssa_dominance is false
    let region = module.get_region(&ctx);
    assert!(!region.deref(&ctx).has_ssa_dominance(&ctx));

    // Create a constant and an output
    let const_val = int_attr(&mut ctx, 32, 42);
    let const_op = ConstantOp::new(&mut ctx, const_val);
    let c_res = const_op.result(&ctx);
    let output_op = OutputOp::new(&mut ctx, vec![c_res]);

    let body = module.get_body(&ctx);
    const_op.get_operation().insert_at_back(body, &ctx);
    output_op.get_operation().insert_at_back(body, &ctx);

    // Verify the entire module IR
    module.declare_numbered_outputs(&ctx).unwrap();
    verify_op(&module, &ctx).expect("hw.module should verify successfully");

    // Print representation
    let ir_str = module.get_operation().disp(&ctx).to_string();
    assert!(ir_str.contains("hw.module"));
    assert!(ir_str.contains("@alu"));
}

#[test]
// Covers named wires and type-preserving bitcasts in a hardware module.
fn test_hw_wire_and_bitcast() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let (module, body) = create_test_module(&mut ctx, "wire_test");

    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let const_val = int_attr(&mut ctx, 8, 0x55);
    let const_op = ConstantOp::new(&mut ctx, const_val);

    let c_res = const_op.result(&ctx);
    let wire_name = "data_bus".to_string().into();
    let wire_op = WireOp::new(&mut ctx, wire_name, c_res);
    assert_eq!(wire_op.result(&ctx).get_type(&ctx), i8);

    let w_res = wire_op.result(&ctx);
    let bitcast_op = BitcastOp::new(&mut ctx, w_res, i8);
    assert_eq!(bitcast_op.result(&ctx).get_type(&ctx), i8);

    let b_res = bitcast_op.result(&ctx);
    let out_op = OutputOp::new(&mut ctx, vec![b_res]);

    const_op.get_operation().insert_at_back(body, &ctx);
    wire_op.get_operation().insert_at_back(body, &ctx);
    bitcast_op.get_operation().insert_at_back(body, &ctx);
    out_op.get_operation().insert_at_back(body, &ctx);

    module.declare_numbered_outputs(&ctx).unwrap();

    verify_op(&module, &ctx).expect("hw.module should verify");
}

#[test]
// Covers width-preserving slice and multi-input concatenation operations.
fn test_hw_concat_and_slice() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let (module, body) = create_test_module(&mut ctx, "concat_test");

    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let i16: TypeHandle = IntegerType::get(&ctx, 16, Signedness::Signless).into();

    let a1 = int_attr(&mut ctx, 8, 0xAB);
    let c1 = ConstantOp::new(&mut ctx, a1);
    let a2 = int_attr(&mut ctx, 8, 0xCD);
    let c2 = ConstantOp::new(&mut ctx, a2);

    let r1 = c1.result(&ctx);
    let r2 = c2.result(&ctx);
    let concat_op = ConcatOp::new(&mut ctx, vec![r1, r2], i16);
    assert_eq!(concat_op.result(&ctx).get_type(&ctx), i16);

    let low_bit = int_attr(&mut ctx, 32, 4);
    let cc_res = concat_op.result(&ctx);
    let slice_op = SliceOp::new(&mut ctx, cc_res, low_bit, i8);
    assert_eq!(slice_op.result(&ctx).get_type(&ctx), i8);

    let s_res = slice_op.result(&ctx);
    let out_op = OutputOp::new(&mut ctx, vec![s_res]);

    c1.get_operation().insert_at_back(body, &ctx);
    c2.get_operation().insert_at_back(body, &ctx);
    concat_op.get_operation().insert_at_back(body, &ctx);
    slice_op.get_operation().insert_at_back(body, &ctx);
    out_op.get_operation().insert_at_back(body, &ctx);

    module.declare_numbered_outputs(&ctx).unwrap();

    verify_op(&module, &ctx).expect("hw.module should verify");
}

#[test]
// Covers array construction, indexing, and element replacement operations.
fn test_hw_array_operations() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let (module, body) = create_test_module(&mut ctx, "array_test");

    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let arr_ty: TypeHandle = ArrayType::get(&ctx, 4, i8).into();

    let a0 = int_attr(&mut ctx, 8, 10);
    let e0 = ConstantOp::new(&mut ctx, a0);
    let a1 = int_attr(&mut ctx, 8, 20);
    let e1 = ConstantOp::new(&mut ctx, a1);
    let a2 = int_attr(&mut ctx, 8, 30);
    let e2 = ConstantOp::new(&mut ctx, a2);
    let a3 = int_attr(&mut ctx, 8, 40);
    let e3 = ConstantOp::new(&mut ctx, a3);

    let r0 = e0.result(&ctx);
    let r1 = e1.result(&ctx);
    let r2 = e2.result(&ctx);
    let r3 = e3.result(&ctx);
    let arr_create = ArrayCreateOp::new(&mut ctx, vec![r0, r1, r2, r3], arr_ty);
    assert_eq!(arr_create.result(&ctx).get_type(&ctx), arr_ty);

    let a_idx = int_attr(&mut ctx, 2, 2);
    let idx = ConstantOp::new(&mut ctx, a_idx);
    let arr_val = arr_create.result(&ctx);
    let idx_val = idx.result(&ctx);
    let arr_get = ArrayGetOp::new(&mut ctx, arr_val, idx_val, i8);
    assert_eq!(arr_get.result(&ctx).get_type(&ctx), i8);

    let g_res = arr_get.result(&ctx);

    // Test ArrayInjectOp
    let a_new_elem = int_attr(&mut ctx, 8, 99);
    let new_elem = ConstantOp::new(&mut ctx, a_new_elem);
    let new_elem_res = new_elem.result(&ctx);
    let arr_inject = ArrayInjectOp::new(&mut ctx, arr_val, idx_val, new_elem_res, arr_ty);
    assert_eq!(arr_inject.result(&ctx).get_type(&ctx), arr_ty);

    let out_op = OutputOp::new(&mut ctx, vec![g_res]);

    e0.get_operation().insert_at_back(body, &ctx);
    e1.get_operation().insert_at_back(body, &ctx);
    e2.get_operation().insert_at_back(body, &ctx);
    e3.get_operation().insert_at_back(body, &ctx);
    arr_create.get_operation().insert_at_back(body, &ctx);
    idx.get_operation().insert_at_back(body, &ctx);
    arr_get.get_operation().insert_at_back(body, &ctx);
    new_elem.get_operation().insert_at_back(body, &ctx);
    arr_inject.get_operation().insert_at_back(body, &ctx);
    out_op.get_operation().insert_at_back(body, &ctx);

    module.declare_numbered_outputs(&ctx).unwrap();

    verify_op(&module, &ctx).expect("hw.module should verify");
}

#[test]
// Covers struct construction, field extraction, explosion, and injection.
fn test_hw_struct_operations() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let (module, body) = create_test_module(&mut ctx, "struct_test");

    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let i16: TypeHandle = IntegerType::get(&ctx, 16, Signedness::Signless).into();

    let f_a: Identifier = "a".try_into().unwrap();
    let f_b: Identifier = "b".try_into().unwrap();

    let struct_ty: TypeHandle = StructType::get(
        &ctx,
        vec![
            StructField::new(f_a.clone(), i8),
            StructField::new(f_b.clone(), i16),
        ],
    )
    .into();

    let a_val = int_attr(&mut ctx, 8, 1);
    let val_a = ConstantOp::new(&mut ctx, a_val);
    let b_val = int_attr(&mut ctx, 16, 2);
    let val_b = ConstantOp::new(&mut ctx, b_val);

    let res_a = val_a.result(&ctx);
    let res_b = val_b.result(&ctx);
    let struct_create = StructCreateOp::new(&mut ctx, vec![res_a, res_b], struct_ty);
    assert_eq!(struct_create.result(&ctx).get_type(&ctx), struct_ty);

    let sc_res1 = struct_create.result(&ctx);
    let extract_a = StructExtractOp::new(&mut ctx, sc_res1, "a".to_string().into(), i8);
    assert_eq!(extract_a.result(&ctx).get_type(&ctx), i8);

    let nva = int_attr(&mut ctx, 8, 99);
    let new_val_a = ConstantOp::new(&mut ctx, nva);
    let sc_res2 = struct_create.result(&ctx);
    let nva_res = new_val_a.result(&ctx);
    let inject_a = StructInjectOp::new(
        &mut ctx,
        sc_res2,
        "a".to_string().into(),
        nva_res,
        struct_ty,
    );
    assert_eq!(inject_a.result(&ctx).get_type(&ctx), struct_ty);

    let sc_res3 = struct_create.result(&ctx);
    let explode = StructExplodeOp::new(&mut ctx, sc_res3, vec![i8, i16]);
    assert_eq!(explode.results(&ctx).len(), 2);

    let e_res = extract_a.result(&ctx);
    let out_op = OutputOp::new(&mut ctx, vec![e_res]);

    val_a.get_operation().insert_at_back(body, &ctx);
    val_b.get_operation().insert_at_back(body, &ctx);
    struct_create.get_operation().insert_at_back(body, &ctx);
    extract_a.get_operation().insert_at_back(body, &ctx);
    new_val_a.get_operation().insert_at_back(body, &ctx);
    inject_a.get_operation().insert_at_back(body, &ctx);
    explode.get_operation().insert_at_back(body, &ctx);
    out_op.get_operation().insert_at_back(body, &ctx);

    module.declare_numbered_outputs(&ctx).unwrap();

    verify_op(&module, &ctx).expect("hw.module should verify");
}

#[test]
// Covers external module declarations and instance construction.
fn test_hw_extern_module_and_instance() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let i1: TypeHandle = IntegerType::get(&ctx, 1, Signedness::Signless).into();
    let ext_name: Identifier = "pll_clk_gen".try_into().unwrap();
    let ext_sig = ModuleType::from_ports(&ctx, &[("ref_clk", i1)], &[("clk", i1)]).unwrap();
    let extern_mod = ExternModuleOp::new(&mut ctx, ext_name.clone(), ext_sig);
    verify_op(&extern_mod, &ctx).expect("hw.module_extern should verify");
    let a_clk = int_attr(&mut ctx, 1, 1);
    let clk_in = ConstantOp::new(&mut ctx, a_clk);

    let clk_res = clk_in.result(&ctx);
    let inst = InstanceOp::new(
        &mut ctx,
        "u_pll".to_string().into(),
        ext_name.into(),
        vec![clk_res],
        vec![i1],
    );
    assert_eq!(inst.results(&ctx).len(), 1);
}

#[test]
// Covers the native hardware type family and its metadata accessors.
fn test_hw_native_types() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let hw_int: TypeHandle = IntType::get(&ctx, 64).into();
    let hw_inout: TypeHandle = InoutType::get(&ctx, hw_int).into();
    let alias_sym: Identifier = "my_custom_bus".try_into().unwrap();
    let hw_alias: TypeHandle = TypeAliasType::get(&ctx, alias_sym, hw_int).into();

    let ir_int = hw_int.disp(&ctx).to_string();
    assert_eq!(ir_int, "hw.int <64>");

    let ir_inout = hw_inout.disp(&ctx).to_string();
    assert_eq!(ir_inout, "hw.inout <hw.int <64>>");

    let ir_alias = hw_alias.disp(&ctx).to_string();
    assert!(ir_alias.contains("hw.typealias") && ir_alias.contains("my_custom_bus"));
}

#[test]
// Covers named enum variants and their explicit encodings.
fn test_hw_enum_type() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let i2: TypeHandle = IntegerType::get(&ctx, 2, Signedness::Signless).into();
    let enum_name: Identifier = "Opcode".try_into().unwrap();
    let add_name: Identifier = "add".try_into().unwrap();
    let sub_name: Identifier = "sub".try_into().unwrap();
    let enum_ty = EnumType::get(
        &ctx,
        enum_name,
        i2,
        vec![
            EnumVariant::new(add_name.clone(), 0),
            EnumVariant::new(sub_name, 1),
        ],
    );

    let enum_ref = enum_ty.deref(&ctx);
    assert_eq!(enum_ref.underlying_type(), i2);
    assert_eq!(enum_ref.get_variant(&add_name).unwrap().value, 0);
    assert_eq!(enum_ref.variants().len(), 2);
    assert!(enum_ref.disp(&ctx).to_string().contains("Opcode"));
}

#[test]
// Covers union construction and variant extraction.
fn test_hw_union_operations() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let (module, body) = create_test_module(&mut ctx, "union_test");

    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let i32: TypeHandle = IntegerType::get(&ctx, 32, Signedness::Signless).into();

    let f_byte: Identifier = "byte_val".try_into().unwrap();
    let f_word: Identifier = "word_val".try_into().unwrap();

    let union_ty: TypeHandle = UnionType::get(
        &ctx,
        vec![
            StructField::new(f_byte.clone(), i8),
            StructField::new(f_word.clone(), i32),
        ],
    )
    .into();

    let b_attr = int_attr(&mut ctx, 8, 0x7F);
    let b_const = ConstantOp::new(&mut ctx, b_attr);
    let b_val = b_const.result(&ctx);

    let union_create = UnionCreateOp::new(&mut ctx, b_val, "byte_val".to_string().into(), union_ty);
    assert_eq!(union_create.result(&ctx).get_type(&ctx), union_ty);

    let u_res = union_create.result(&ctx);
    let union_extract = UnionExtractOp::new(&mut ctx, u_res, "byte_val".to_string().into(), i8);
    assert_eq!(union_extract.result(&ctx).get_type(&ctx), i8);

    let ext_res = union_extract.result(&ctx);
    let out_op = OutputOp::new(&mut ctx, vec![ext_res]);

    b_const.get_operation().insert_at_back(body, &ctx);
    union_create.get_operation().insert_at_back(body, &ctx);
    union_extract.get_operation().insert_at_back(body, &ctx);
    out_op.get_operation().insert_at_back(body, &ctx);

    module.declare_numbered_outputs(&ctx).unwrap();

    verify_op(&module, &ctx).expect("hw.module with union ops should verify");
}

#[test]
// Covers parameter declarations, values, and hierarchical path metadata.
fn test_hw_parameters_and_hierpath() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let param_name: Identifier = "DATA_WIDTH".try_into().unwrap();
    let param_decl = ParamDeclOp::new(
        &mut ctx,
        param_name,
        "i32".to_string().into(),
        "32".to_string().into(),
    );
    verify_op(&param_decl, &ctx).expect("hw.param_decl should verify");

    let i32_ty: TypeHandle = IntegerType::get(&ctx, 32, Signedness::Signless).into();
    let param_val = ParamValueOp::new(&mut ctx, "DATA_WIDTH".to_string().into(), i32_ty);
    assert_eq!(param_val.result(&ctx).get_type(&ctx), i32_ty);

    let path_name: Identifier = "npath_core_alu".try_into().unwrap();
    let hier_path = HierPathOp::new(
        &mut ctx,
        path_name,
        "top.cpu_tile.core.alu".to_string().into(),
    );
    verify_op(&hier_path, &ctx).expect("hw.hierpath should verify");
}

#[test]
// Covers module input/output accessors and output operand ordering.
fn test_hw_module_ports_and_output_accessors() {
    let mut ctx = Context::new();
    register_all(&mut ctx);

    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let i1: TypeHandle = IntegerType::get(&ctx, 1, Signedness::Signless).into();
    let module = {
        let sig = signature(&ctx, vec![i8, i1]);
        ModuleOp::new(&mut ctx, "ports".try_into().unwrap(), sig)
    };
    let body = module.get_body(&ctx);
    let input = module.get_input(&ctx, 0);
    let output = OutputOp::new(&mut ctx, vec![input]);
    output.get_operation().insert_at_back(body, &ctx);

    assert_eq!(module.num_inputs(&ctx), 2);
    assert_eq!(module.get_input(&ctx, 0).get_type(&ctx), i8);
    assert_eq!(module.get_input(&ctx, 1).get_type(&ctx), i1);
    assert_eq!(output.get_num_outputs(&ctx), 1);
    assert_eq!(output.get_output(&ctx, 0).get_type(&ctx), i8);
    module.declare_numbered_outputs(&ctx).unwrap();
    verify_op(&module, &ctx).expect("module ports and output should verify");
}

#[test]
// Proves wire identity and bitcast accessors remain observable through the API.
fn test_hw_wire_identity_and_bitcast_accessors() {
    let mut ctx = Context::new();
    register_all(&mut ctx);
    let (module, body) = create_test_module(&mut ctx, "wire_accessors");
    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let constant_attr = int_attr(&mut ctx, 8, 0xA5);
    let constant = ConstantOp::new(&mut ctx, constant_attr);
    let constant_result = constant.result(&ctx);
    let wire = WireOp::new(&mut ctx, "payload".to_string().into(), constant_result);
    let wire_result = wire.result(&ctx);
    let bitcast = BitcastOp::new(&mut ctx, wire_result, i8);
    let bitcast_result = bitcast.result(&ctx);
    let output = OutputOp::new(&mut ctx, vec![bitcast_result]);

    constant.get_operation().insert_at_back(body, &ctx);
    wire.get_operation().insert_at_back(body, &ctx);
    bitcast.get_operation().insert_at_back(body, &ctx);
    output.get_operation().insert_at_back(body, &ctx);

    assert_eq!(wire.name(&ctx).unwrap().as_str(), "payload");
    assert_eq!(wire.input(&ctx), constant.result(&ctx));
    assert_eq!(bitcast.input(&ctx), wire.result(&ctx));
    assert_eq!(bitcast.result(&ctx).get_type(&ctx), i8);
    module.declare_numbered_outputs(&ctx).unwrap();
    verify_op(&module, &ctx).expect("wire identity graph should verify");
}

#[test]
// Covers instance and external-module symbol metadata.
fn test_hw_instance_and_external_module_metadata() {
    let mut ctx = Context::new();
    register_all(&mut ctx);
    let i1: TypeHandle = IntegerType::get(&ctx, 1, Signedness::Signless).into();
    let name: Identifier = "clock_source".try_into().unwrap();
    let ext_sig = ModuleType::from_ports(&ctx, &[("enable", i1)], &[("clk", i1)]).unwrap();
    let external = ExternModuleOp::new(&mut ctx, name.clone(), ext_sig);
    let input_attr = int_attr(&mut ctx, 1, 1);
    let input = ConstantOp::new(&mut ctx, input_attr);
    let input_result = input.result(&ctx);
    let instance = InstanceOp::new(
        &mut ctx,
        "u_clock".to_string().into(),
        name.clone().into(),
        vec![input_result],
        vec![i1],
    );

    assert_eq!(instance.instance_name(&ctx).unwrap().as_str(), "u_clock");
    let instance_module: Identifier = instance.module_name(&ctx).unwrap().into();
    assert_eq!(instance_module, name);
    assert_eq!(instance.results(&ctx).len(), 1);
    assert_eq!(external.get_operation().deref(&ctx).get_num_results(), 0);
}

#[test]
// Covers array shape metadata and indexed access result types.
fn test_hw_array_shape_and_index_operations() {
    let mut ctx = Context::new();
    register_all(&mut ctx);
    let (module, body) = create_test_module(&mut ctx, "array_shapes");
    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let i2: TypeHandle = IntegerType::get(&ctx, 2, Signedness::Signless).into();
    let array_ty = ArrayType::get(&ctx, 3, i8);
    assert_eq!(array_ty.deref(&ctx).size(), 3);
    assert_eq!(array_ty.deref(&ctx).element_type(), i8);

    let mut values = Vec::new();
    for value in 0..3 {
        let value_attr = int_attr(&mut ctx, 8, value);
        values.push(ConstantOp::new(&mut ctx, value_attr));
    }
    let value_results = values.iter().map(|value| value.result(&ctx)).collect();
    let array = ArrayCreateOp::new(&mut ctx, value_results, array_ty.into());
    let index_attr = int_attr(&mut ctx, 2, 1);
    let index = ConstantOp::new(&mut ctx, index_attr);
    let array_result = array.result(&ctx);
    let index_result = index.result(&ctx);
    let get = ArrayGetOp::new(&mut ctx, array_result, index_result, i8);
    let get_result = get.result(&ctx);
    let output = OutputOp::new(&mut ctx, vec![get_result]);

    for value in values {
        value.get_operation().insert_at_back(body, &ctx);
    }
    index.get_operation().insert_at_back(body, &ctx);
    array.get_operation().insert_at_back(body, &ctx);
    get.get_operation().insert_at_back(body, &ctx);
    output.get_operation().insert_at_back(body, &ctx);
    assert_eq!(get.result(&ctx).get_type(&ctx), i8);
    assert_eq!(i2, index.result(&ctx).get_type(&ctx));
    module.declare_numbered_outputs(&ctx).unwrap();
    verify_op(&module, &ctx).expect("array shape graph should verify");
}

#[test]
// Covers struct, union, and enum metadata lookup behavior.
fn test_hw_struct_union_and_enum_metadata() {
    let mut ctx = Context::new();
    register_all(&mut ctx);
    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let i16: TypeHandle = IntegerType::get(&ctx, 16, Signedness::Signless).into();
    let byte: Identifier = "byte".try_into().unwrap();
    let word: Identifier = "word".try_into().unwrap();
    let fields = vec![
        StructField::new(byte.clone(), i8),
        StructField::new(word.clone(), i16),
    ];
    let struct_ty = StructType::get(&ctx, fields.clone());
    let union_ty = UnionType::get(&ctx, fields);

    {
        let struct_ref = struct_ty.deref(&ctx);
        assert_eq!(struct_ref.num_fields(), 2);
        assert_eq!(struct_ref.get_field_index(&word), Some(1));
        assert_eq!(struct_ref.get_field_type(&byte), Some(i8));
        let union_ref = union_ty.deref(&ctx);
        assert_eq!(union_ref.get_field_type(&word), Some(i16));
    }

    let enum_ty = EnumType::get(
        &ctx,
        "Opcode".try_into().unwrap(),
        i8,
        vec![EnumVariant::new("idle".try_into().unwrap(), 0)],
    );
    assert_eq!(enum_ty.deref(&ctx).variants()[0].value, 0);
    assert_eq!(
        enum_ty
            .deref(&ctx)
            .get_variant(&"idle".try_into().unwrap())
            .unwrap()
            .name
            .to_string(),
        "idle"
    );

    let alias = TypeAliasType::get(&ctx, "Byte".try_into().unwrap(), i8);
    assert_eq!(alias.deref(&ctx).inner_type(), i8);
}

#[test]
// Covers first-class module type signatures and printed IR representation.
fn test_hw_module_type_and_printed_ir() {
    let mut ctx = Context::new();
    register_all(&mut ctx);
    let i8: TypeHandle = IntegerType::get(&ctx, 8, Signedness::Signless).into();
    let input: Identifier = "input".try_into().unwrap();
    let output: Identifier = "output".try_into().unwrap();
    let signature = pliron_circt::hw::ModuleType::get(
        &ctx,
        vec![StructField::new(input, i8)],
        vec![StructField::new(output, i8)],
    );
    let signature_text = signature.disp(&ctx).to_string();
    assert!(signature_text.contains("hw.module_type"));
    assert_eq!(signature.deref(&ctx).num_inputs(), 1);
    assert_eq!(signature.deref(&ctx).num_outputs(), 1);
}

// -----------------------------------------------------------------------------
// Module signatures and instance checking (audit M3)
// -----------------------------------------------------------------------------

mod signatures {
    use pliron::{
        builtin::{
            op_interfaces::{OneRegionInterface, SingleBlockRegionInterface},
            ops::ModuleOp as TopOp,
            types::{IntegerType, Signedness},
        },
        combine::Parser,
        context::Context,
        identifier::Identifier,
        irfmt::parsers::spaced,
        location::Source,
        op::{Op, verify_op},
        operation::Operation,
        parsable::{State, state_stream_from_iterator},
        printable::Printable,
        r#type::TypeHandle,
        value::Value,
    };
    use pliron_circt::{
        hw::{self, ExternModuleOp, InstanceOp, ModuleOp, ModuleType, OutputOp},
        register_all,
    };

    fn ctx() -> Context {
        let mut ctx = Context::new();
        register_all(&mut ctx);
        ctx
    }

    fn i8(ctx: &Context) -> TypeHandle {
        IntegerType::get(ctx, 8, Signedness::Signless).into()
    }

    fn i1(ctx: &Context) -> TypeHandle {
        IntegerType::get(ctx, 1, Signedness::Signless).into()
    }

    /// `module @name(a: i8) -> (y: i8)` whose body is `y = a`, or, when
    /// `callee` is given, `y = callee(a)` with `y` of the instance's claimed
    /// result type, so only the instance itself can disagree with the callee.
    fn passthrough(ctx: &mut Context, name: &str, callee: Option<(&str, TypeHandle)>) -> ModuleOp {
        let t = i8(ctx);
        let out_ty = callee.map_or(t, |(_, ty)| ty);
        let sig = ModuleType::from_ports(ctx, &[("a", t)], &[("y", out_ty)]).unwrap();
        let module = ModuleOp::new(ctx, name.try_into().unwrap(), sig);
        let body = module.get_body(ctx);
        let a = module.get_input(ctx, 0);
        let y: Value = match callee {
            None => a,
            Some((callee, result_ty)) => {
                let inst = InstanceOp::new(
                    ctx,
                    format!("u_{callee}").into(),
                    Identifier::try_from(callee).unwrap().into(),
                    vec![a],
                    vec![result_ty],
                );
                inst.get_operation().insert_at_back(body, ctx);
                inst.results(ctx)[0]
            }
        };
        let out = OutputOp::new(ctx, vec![y]);
        out.get_operation().insert_at_back(body, ctx);
        module
    }

    #[test]
    fn module_records_its_ports() {
        let mut ctx = ctx();
        let m = passthrough(&mut ctx, "top", None);
        verify_op(&m, &ctx).unwrap();
        let ports = m.ports(&ctx).unwrap();
        assert_eq!(ports.inputs.len(), 1);
        assert_eq!(ports.outputs.len(), 1);
        assert_eq!(ports.outputs[0].name.to_string(), "y");
    }

    #[test]
    fn output_must_match_declared_outputs() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let sig = ModuleType::from_ports(&ctx, &[("a", t)], &[("y", t), ("z", t)]).unwrap();
        let m = ModuleOp::new(&mut ctx, "top".try_into().unwrap(), sig);
        let a = m.get_input(&ctx, 0);
        let out = OutputOp::new(&mut ctx, vec![a]);
        out.get_operation().insert_at_back(m.get_body(&ctx), &ctx);
        let err = verify_op(&m, &ctx).unwrap_err().to_string();
        assert!(err.contains("hw.output operand count (1)"), "{err}");
    }

    #[test]
    fn output_type_must_match_port_type() {
        let mut ctx = ctx();
        let (t8, t1) = (i8(&ctx), i1(&ctx));
        let sig = ModuleType::from_ports(&ctx, &[("a", t8)], &[("y", t1)]).unwrap();
        let m = ModuleOp::new(&mut ctx, "top".try_into().unwrap(), sig);
        let a = m.get_input(&ctx, 0);
        let out = OutputOp::new(&mut ctx, vec![a]);
        out.get_operation().insert_at_back(m.get_body(&ctx), &ctx);
        let err = verify_op(&m, &ctx).unwrap_err().to_string();
        assert!(err.contains("port 'y'"), "{err}");
    }

    #[test]
    fn module_must_end_with_output() {
        let mut ctx = ctx();
        let sig = ModuleType::from_ports(&ctx, &[], &[]).unwrap();
        let m = ModuleOp::new(&mut ctx, "top".try_into().unwrap(), sig);
        assert!(verify_op(&m, &ctx).is_err());
    }

    #[test]
    fn port_names_must_be_unique() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let sig = ModuleType::from_ports(&ctx, &[("a", t)], &[("a", t)]).unwrap();
        let m = ModuleOp::new(&mut ctx, "top".try_into().unwrap(), sig);
        let a = m.get_input(&ctx, 0);
        let out = OutputOp::new(&mut ctx, vec![a]);
        out.get_operation().insert_at_back(m.get_body(&ctx), &ctx);
        let err = verify_op(&m, &ctx).unwrap_err().to_string();
        assert!(err.contains("duplicate port name 'a'"), "{err}");
    }

    #[test]
    fn output_outside_a_module_is_rejected() {
        let mut ctx = ctx();
        let top = TopOp::new(&mut ctx, "design".try_into().unwrap());
        let out = OutputOp::new(&mut ctx, vec![]);
        top.append_operation(&mut ctx, out.get_operation(), 0);
        assert!(verify_op(&out, &ctx).is_err());
    }

    #[test]
    fn design_resolves_instances_and_externs() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let leaf = passthrough(&mut ctx, "leaf", None);
        let top = passthrough(&mut ctx, "top", Some(("leaf", t)));
        let sig = ModuleType::from_ports(&ctx, &[("a", t)], &[("y", t)]).unwrap();
        let ext = ExternModuleOp::new(&mut ctx, "macro".try_into().unwrap(), sig);
        let uses_ext = passthrough(&mut ctx, "uses_ext", Some(("macro", t)));
        hw::validate_design(&ctx, &[leaf, top, uses_ext], &[ext]).unwrap();
    }

    #[test]
    fn instance_result_type_must_match_callee() {
        let mut ctx = ctx();
        let t1 = i1(&ctx);
        let leaf = passthrough(&mut ctx, "leaf", None);
        // leaf returns i8, but the instance claims i1.
        let top = passthrough(&mut ctx, "top", Some(("leaf", t1)));
        let err = match hw::validate_modules(&ctx, &[leaf, top]) {
            Err(e) => e.to_string(),
            Ok(()) => String::new(),
        };
        assert!(
            err.contains("hw.instance result"),
            "accepted mismatched instance: {err}"
        );
    }

    #[test]
    fn unresolved_instance_is_rejected() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let top = passthrough(&mut ctx, "top", Some(("missing", t)));
        assert!(hw::validate_modules(&ctx, &[top]).is_err());
    }

    #[test]
    fn recursive_instantiation_is_rejected() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let a = passthrough(&mut ctx, "a", Some(("b", t)));
        let b = passthrough(&mut ctx, "b", Some(("a", t)));
        let err = hw::validate_modules(&ctx, &[a, b]).unwrap_err().to_string();
        assert!(err.contains("recursive module instantiation"), "{err}");
        let self_loop = passthrough(&mut ctx, "self_loop", Some(("self_loop", t)));
        assert!(hw::validate_modules(&ctx, &[self_loop]).is_err());
    }

    #[test]
    fn instance_is_checked_through_the_symbol_table() {
        let mut ctx = ctx();
        let (t8, t1) = (i8(&ctx), i1(&ctx));
        let design = TopOp::new(&mut ctx, "design".try_into().unwrap());
        let leaf = passthrough(&mut ctx, "leaf", None);
        let good = passthrough(&mut ctx, "good", Some(("leaf", t8)));
        design.append_operation(&mut ctx, leaf.get_operation(), 0);
        design.append_operation(&mut ctx, good.get_operation(), 0);
        verify_op(&design, &ctx).unwrap();

        let bad = passthrough(&mut ctx, "bad", Some(("leaf", t1)));
        design.append_operation(&mut ctx, bad.get_operation(), 0);
        assert!(verify_op(&design, &ctx).is_err());
    }

    #[test]
    fn signature_survives_print_and_parse() {
        let mut ctx = ctx();
        let m = passthrough(&mut ctx, "top", None);
        let text = m.get_operation().disp(&ctx).to_string();
        assert!(text.contains("hw.module_type"), "{text}");

        let mut ctx2 = self::ctx();
        let stream =
            state_stream_from_iterator(text.chars(), State::new(&mut ctx2, Source::InMemory));
        let (parsed, _) = spaced(Operation::top_level_parser()).parse(stream).unwrap();
        let parsed = Operation::get_op::<ModuleOp>(parsed, &ctx2).unwrap();
        verify_op(&parsed, &ctx2).unwrap();
        let ports = parsed.ports(&ctx2).unwrap();
        assert_eq!(ports.inputs[0].name.to_string(), "a");
        assert_eq!(ports.outputs[0].name.to_string(), "y");
    }

    // Silence unused-import warnings for traits used only through methods.
    #[allow(dead_code)]
    fn _traits(m: &TopOp, ctx: &Context) {
        let _ = m.get_region(ctx);
        let _ = SingleBlockRegionInterface::get_body(m, ctx, 0);
    }
}

// -----------------------------------------------------------------------------
// Combinational cycles (audit H4, H6)
// -----------------------------------------------------------------------------

mod cycles {
    use pliron::{
        basic_block::BasicBlock,
        builtin::types::{IntegerType, Signedness},
        context::{Context, Ptr},
        op::{Op, verify_op},
        operation::Operation,
        r#type::TypeHandle,
        value::Value,
    };
    use pliron_circt::{
        comb::{AddOp, NotOp},
        hw::{ModuleOp, ModuleType, OutputOp, WireOp},
        register_all,
        seq::{ClockType, CompRegOp, FirRegOp, ResetType},
        sv::BinaryExprOp,
    };

    fn ctx() -> Context {
        let mut ctx = Context::new();
        register_all(&mut ctx);
        ctx
    }

    fn i8(ctx: &Context) -> TypeHandle {
        IntegerType::get(ctx, 8, Signedness::Signless).into()
    }

    /// A module with the given inputs; `build` fills the body and returns the
    /// values to drive as outputs.
    fn module(
        ctx: &mut Context,
        inputs: &[(&str, TypeHandle)],
        build: impl FnOnce(&mut Context, Ptr<BasicBlock>, Vec<Value>) -> Vec<Value>,
    ) -> ModuleOp {
        let sig = ModuleType::from_ports(ctx, inputs, &[]).unwrap();
        let m = ModuleOp::new(ctx, "top".try_into().unwrap(), sig);
        let body = m.get_body(ctx);
        let args = (0..inputs.len()).map(|i| m.get_input(ctx, i)).collect();
        let outs = build(ctx, body, args);
        let out = OutputOp::new(ctx, outs);
        out.get_operation().insert_at_back(body, ctx);
        m.declare_numbered_outputs(ctx).unwrap();
        m
    }

    fn append(ctx: &Context, body: Ptr<BasicBlock>, op: &impl Op) {
        op.get_operation().insert_at_back(body, ctx);
    }

    /// Replace operand `index` of `op` with `value`, closing a loop.
    fn rewire(ctx: &Context, op: &impl Op, index: usize, value: Value) {
        Operation::replace_operand(op.get_operation(), ctx, index, value);
    }

    fn cycle_error(ctx: &Context, m: &ModuleOp) -> String {
        match verify_op(m, ctx) {
            Err(e) => e.to_string(),
            Ok(()) => panic!("combinational cycle was accepted"),
        }
    }

    #[test]
    fn self_loop_is_rejected() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let m = module(&mut ctx, &[("x", t)], |ctx, body, a| {
            let add = AddOp::new(ctx, vec![a[0], a[0]], t);
            append(ctx, body, &add);
            let sum = add.result(ctx);
            rewire(ctx, &add, 1, sum);
            vec![sum]
        });
        assert!(cycle_error(&ctx, &m).contains("combinational cycle"));
    }

    /// H6: `hw.wire` used to be missing from the list of combinational ops.
    #[test]
    fn loop_through_hw_wire_is_rejected() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let m = module(&mut ctx, &[("x", t)], |ctx, body, a| {
            let add = AddOp::new(ctx, vec![a[0], a[0]], t);
            append(ctx, body, &add);
            let sum = add.result(ctx);
            let wire = WireOp::new(ctx, "w".to_string().into(), sum);
            append(ctx, body, &wire);
            let looped = wire.result(ctx);
            rewire(ctx, &add, 1, looped);
            vec![looped]
        });
        let err = cycle_error(&ctx, &m);
        assert!(err.contains("hw.wire") && err.contains("comb.add"), "{err}");
    }

    /// The H4 printer recursion needed a loop of `sv` expressions. The verifier
    /// now rejects it before anything can print it.
    #[test]
    fn loop_of_sv_expressions_is_rejected() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let m = module(&mut ctx, &[("x", t)], |ctx, body, a| {
            let e = BinaryExprOp::new(ctx, "+", a[0], a[0], t);
            append(ctx, body, &e);
            let r = e.result(ctx);
            rewire(ctx, &e, 0, r);
            vec![r]
        });
        cycle_error(&ctx, &m);
    }

    #[test]
    fn register_breaks_the_loop() {
        let mut ctx = ctx();
        let (t, clk) = (i8(&ctx), ClockType::get(&ctx).into());
        // q = reg(q + x): a counter-like feedback loop through a register.
        let m = module(&mut ctx, &[("clk", clk), ("x", t)], |ctx, body, a| {
            let add = AddOp::new(ctx, vec![a[1], a[1]], t);
            append(ctx, body, &add);
            let reg = CompRegOp::new(ctx, a[0], add.result(ctx), t);
            append(ctx, body, &reg);
            let q = reg.result(ctx);
            rewire(ctx, &add, 0, q);
            vec![q]
        });
        verify_op(&m, &ctx).unwrap();
    }

    /// With an asynchronous reset the reset value reaches the output while
    /// reset is asserted, so a reset value computed from the output is a
    /// combinational loop (and, since the seq contract work, also a
    /// non-constant asynchronous reset value). With a synchronous reset it is
    /// sampled at the edge.
    #[test]
    fn async_reset_value_loop_is_rejected_sync_is_not() {
        for is_async in [true, false] {
            let mut ctx = ctx();
            let t = i8(&ctx);
            let clk: TypeHandle = ClockType::get(&ctx).into();
            let rst: TypeHandle = ResetType::get(&ctx).into();
            let m = module(
                &mut ctx,
                &[("clk", clk), ("rst", rst), ("d", t)],
                |ctx, body, a| {
                    let not = NotOp::new(ctx, a[2], t);
                    append(ctx, body, &not);
                    let reg = FirRegOp::new(
                        ctx,
                        a[0],
                        a[2],
                        a[1],
                        not.result(ctx),
                        t,
                        is_async,
                        "active_high",
                    );
                    append(ctx, body, &reg);
                    let q = reg.result(ctx);
                    rewire(ctx, &not, 0, q);
                    vec![q]
                },
            );
            assert_eq!(
                verify_op(&m, &ctx).is_err(),
                is_async,
                "is_async_reset = {is_async}"
            );
        }
    }

    const DEEP: usize = 100_000;

    /// H4: a deep chain used to overflow the recursive search.
    #[test]
    fn deep_acyclic_chain_verifies() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let m = module(&mut ctx, &[("x", t)], |ctx, body, a| {
            let mut v = a[0];
            for _ in 0..DEEP {
                let not = NotOp::new(ctx, v, t);
                append(ctx, body, &not);
                v = not.result(ctx);
            }
            vec![v]
        });
        verify_op(&m, &ctx).unwrap();
    }

    #[test]
    fn deep_cycle_is_found() {
        let mut ctx = ctx();
        let t = i8(&ctx);
        let m = module(&mut ctx, &[("x", t)], |ctx, body, a| {
            let first = NotOp::new(ctx, a[0], t);
            append(ctx, body, &first);
            let mut v = first.result(ctx);
            for _ in 1..DEEP {
                let not = NotOp::new(ctx, v, t);
                append(ctx, body, &not);
                v = not.result(ctx);
            }
            rewire(ctx, &first, 0, v);
            vec![v]
        });
        let err = cycle_error(&ctx, &m);
        assert!(err.contains(&format!("({DEEP} ops)")), "{err}");
        assert!(err.len() < 1000, "message is {} bytes", err.len());
    }
}
