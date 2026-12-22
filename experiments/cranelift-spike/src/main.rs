//! Bağımsız deneme: Cranelift ile `main` üret, libc `write` çağır, nesne dosyası yaz.
use cranelift_codegen::Context;
use cranelift_codegen::ir::{AbiParam, InstBuilder, types};
use cranelift_codegen::isa;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{DataDescription, Linkage, Module, default_libcall_names};
use cranelift_object::{ObjectBuilder, ObjectModule};

fn main() {
    let mut fb = settings::builder();
    fb.set("is_pic", "true").unwrap();
    let isa = isa::lookup(target_lexicon::Triple::host())
        .unwrap()
        .finish(settings::Flags::new(fb))
        .unwrap();
    let ptr = isa.pointer_type();
    let cc = isa.default_call_conv();
    let fcfg = isa.frontend_config();
    let mut m = ObjectModule::new(ObjectBuilder::new(isa, "spike", default_libcall_names()).unwrap());

    let msg = b"Merhaba from Cranelift\n";
    let data = m.declare_data("msg", Linkage::Local, false, false).unwrap();
    let mut dd = DataDescription::new();
    dd.define(msg.to_vec().into_boxed_slice());
    m.define_data(data, &dd).unwrap();

    let mut wsig = m.make_signature();
    wsig.call_conv = cc;
    wsig.params = vec![AbiParam::new(types::I32), AbiParam::new(ptr), AbiParam::new(ptr)];
    wsig.returns = vec![AbiParam::new(ptr)];
    let write = m.declare_function("write", Linkage::Import, &wsig).unwrap();

    let mut msig = m.make_signature();
    msig.call_conv = cc;
    msig.returns = vec![AbiParam::new(types::I32)];
    let main = m.declare_function("main", Linkage::Export, &msig).unwrap();

    let mut ctx = Context::new();
    ctx.func.signature = msig;
    let mut fctx = FunctionBuilderContext::new();
    {
        let mut b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
        let blk = b.create_block();
        b.switch_to_block(blk);
        let wf = m.declare_func_in_func(write, b.func);
        let gv = m.declare_data_in_func(data, b.func);
        let p = b.ins().symbol_value(ptr, gv);
        let fd = b.ins().iconst(types::I32, 1);
        let n = b.ins().iconst(ptr, msg.len() as i64);
        b.ins().call(wf, &[fd, p, n]);
        let z = b.ins().iconst(types::I32, 0);
        b.ins().return_(&[z]);
        b.seal_all_blocks();
        b.finalize(fcfg);
    }
    m.define_function(main, &mut ctx).unwrap();
    let bytes = m.finish().emit().unwrap();
    std::fs::write("spike.o", bytes).unwrap();
    println!("spike.o yazıldı");
}
