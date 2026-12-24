//! Aşama 5G: KADİR IR → WebAssembly (.wasm) arka ucu + JavaScript/HTML köprüsü.
//! `wasm-encoder` ile modül üretir, `wasmparser` ile doğrular.

use kadir_ir::{BinKind, BlockId, CmpKind, Inst, Module as IrModule, Term, Ty};
use wasm_encoder::{
    BlockType, CodeSection, ConstExpr, DataSection, EntityType, ExportKind, ExportSection,
    Function, FunctionSection, ImportSection, Instruction as WInst, MemArg, MemorySection,
    MemoryType, Module, TypeSection, ValType,
};

const STR_BASE_OFFSET: u32 = 1024;

pub struct WasmEmit {
    pub wasm_bytes: Vec<u8>,
    pub js_bridge: String,
    pub html_template: String,
}

pub fn emit_wasm(ir: &IrModule, wasm_filename: &str) -> Result<WasmEmit, String> {
    let mut module = Module::new();

    // 1. Tipler
    // 0: (i32, i32) -> ()  (yaz_metin / hata)
    // 1: (i64) -> ()       (yaz_tam)
    // 2: (f64) -> ()       (yaz_ondalik)
    // 3: (i32) -> ()       (yaz_mantik)
    // 4: () -> ()          (yaz_satir_sonu / ana)
    let mut types = TypeSection::new();
    types.ty().function([ValType::I32, ValType::I32], []);
    types.ty().function([ValType::I64], []);
    types.ty().function([ValType::F64], []);
    types.ty().function([ValType::I32], []);
    types.ty().function([], []);
    module.section(&types);

    // 2. İçe aktarılan JS konak işlevleri
    let mut imports = ImportSection::new();
    imports.import("kadir", "yaz_metin", EntityType::Function(0)); // fn 0
    imports.import("kadir", "yaz_tam", EntityType::Function(1)); // fn 1
    imports.import("kadir", "yaz_ondalik", EntityType::Function(2)); // fn 2
    imports.import("kadir", "yaz_mantik", EntityType::Function(3)); // fn 3
    imports.import("kadir", "yaz_satir_sonu", EntityType::Function(4)); // fn 4
    imports.import("kadir", "hata", EntityType::Function(0)); // fn 5
    module.section(&imports);

    let ana_fn_idx = 6u32;

    // 3. Tanımlı işlevler: yalnızca `ana` (fn 6, type 4)
    let mut functions = FunctionSection::new();
    functions.function(4);
    module.section(&functions);

    // 4. Doğrusal bellek
    let mut memories = MemorySection::new();
    memories.memory(MemoryType {
        minimum: 1,
        maximum: Some(256),
        memory64: false,
        shared: false,
        page_size_log2: None,
    });
    module.section(&memories);

    // 5. Dışa aktarmalar
    let mut exports = ExportSection::new();
    exports.export("ana", ExportKind::Func, ana_fn_idx);
    exports.export("bellek", ExportKind::Memory, 0);
    module.section(&exports);

    // 6. Metin sabitlerini veri bölümüne yerleştir
    let mut str_blob = Vec::new();
    let mut str_locs: Vec<(u32, u32)> = Vec::with_capacity(ir.strings.len());
    for s in &ir.strings {
        let off = STR_BASE_OFFSET + str_blob.len() as u32;
        let bytes = s.as_bytes();
        str_blob.extend_from_slice(bytes);
        str_locs.push((off, bytes.len() as u32));
    }
    // Metin yazmaçları ve yerelleri için (ptr: i32, len: i32) yerine
    // bellek içi 8 baytlık (ptr: i32, len: i32) tanımlayıcı blokları da kullanabiliriz;
    // basitlik için her `Str` yazmacı `i64 = ((off as u64) << 32) | (len as u64)` olarak taşınır!

    // 7. Kod bölümü: `ir.main` -> Wasm CFG durum makinesi
    let main = &ir.main;
    let nb = main.blocks.len();
    let mut local_types: Vec<ValType> = Vec::new();
    // Yereller: 0..locals.len()
    for t in &main.locals {
        local_types.push(wasm_val_ty(*t));
    }
    // Yazmaçlar: locals.len()..locals.len()+regs.len()
    let reg_base = main.locals.len() as u32;
    for t in &main.regs {
        local_types.push(wasm_val_ty(*t));
    }
    // `pc` yereli: son yerel
    let pc_local = reg_base + main.regs.len() as u32;
    local_types.push(ValType::I32);

    let mut f = Function::new(local_types.into_iter().map(|t| (1u32, t)));

    // `pc = 0`
    f.instruction(&WInst::I32Const(0));
    f.instruction(&WInst::LocalSet(pc_local));

    // Dış döngü: bloklar arası sıçrama
    f.instruction(&WInst::Loop(BlockType::Empty)); // depth 0 = loop
    // İç içe (nb) blok aç; en içte `br_table` ile hedef bloğa atla
    for _ in 0..nb {
        f.instruction(&WInst::Block(BlockType::Empty));
    }
    f.instruction(&WInst::LocalGet(pc_local));
    let targets: Vec<u32> = (0..nb as u32).collect();
    f.instruction(&WInst::BrTable(targets.into(), nb as u32));

    let order = kadir_ir::rpo_order(main);
    // Blokları sırayla (0..nb) değil, doğrudan 0..nb sırasıyla kapatıyoruz; `br_table` hedefi `i` olan
    // `Block` i'yi kırıp i. bloğun gövdesini çalıştırır!
    let mut order_set = vec![false; nb];
    for &b in &order {
        order_set[b] = true;
    }

    for bi in 0..nb {
        f.instruction(&WInst::End); // `Block` bi'yi kapat -> artık bi. blok kodu
        if order_set[bi] {
            let blk = &main.blocks[bi];
            for inst in &blk.insts {
                emit_wasm_inst(&mut f, inst, reg_base, &str_locs, &main.regs)?;
            }
            match &blk.term {
                Term::Jump(BlockId(t)) => {
                    f.instruction(&WInst::I32Const(*t as i32));
                    f.instruction(&WInst::LocalSet(pc_local));
                    // En dış döngüye dön (kalan `nb - 1 - bi` blok + 1 loop = `nb - bi`)
                    f.instruction(&WInst::Br((nb - bi) as u32));
                }
                Term::Branch {
                    cond,
                    then_: BlockId(t),
                    else_: BlockId(e),
                } => {
                    f.instruction(&WInst::LocalGet(reg_base + cond.0));
                    f.instruction(&WInst::If(BlockType::Empty));
                    f.instruction(&WInst::I32Const(*t as i32));
                    f.instruction(&WInst::LocalSet(pc_local));
                    f.instruction(&WInst::Else);
                    f.instruction(&WInst::I32Const(*e as i32));
                    f.instruction(&WInst::LocalSet(pc_local));
                    f.instruction(&WInst::End);
                    f.instruction(&WInst::Br((nb - bi) as u32));
                }
                Term::Return | Term::ReturnVal(_) | Term::ReturnErr => {
                    f.instruction(&WInst::Return);
                }
            }
        } else {
            f.instruction(&WInst::Return);
        }
    }
    f.instruction(&WInst::End); // Loop sonu
    f.instruction(&WInst::End); // Function sonu

    let mut codes = CodeSection::new();
    codes.function(&f);
    module.section(&codes);

    // 8. Data section
    if !str_blob.is_empty() {
        let mut data = DataSection::new();
        data.active(0, &ConstExpr::i32_const(STR_BASE_OFFSET as i32), str_blob);
        module.section(&data);
    }

    let wasm_bytes = module.finish();

    // 9. `wasmparser` ile doğrula
    wasmparser::Validator::new()
        .validate_all(&wasm_bytes)
        .map_err(|e| format!("Üretilen WebAssembly modülü doğrulanamadı: {e}"))?;

    let js_bridge = format!(
        r#"// KADİR WebAssembly JavaScript Köprüsü
export async function kadirCalistir(wasmYolu = "{wasm_filename}", ciktiAlani = null) {{
    let bellek = null;
    const decoder = new TextDecoder("utf-8");
    let satirTampon = "";
    const ciktiSatirlari = [];

    const yazdir = (parca) => {{
        satirTampon += parca;
    }};
    const satirBitir = () => {{
        ciktiSatirlari.push(satirTampon);
        if (ciktiAlani) {{
            ciktiAlani.textContent += satirTampon + "\n";
        }} else {{
            console.log(satirTampon);
        }}
        satirTampon = "";
    }};

    const okuMetin = (ptr, len) => {{
        const bytes = new Uint8Array(bellek.buffer, ptr >>> 0, len >>> 0);
        return decoder.decode(bytes);
    }};

    const imports = {{
        kadir: {{
            yaz_metin: (ptr, len) => {{ yazdir(okuMetin(ptr, len)); satirBitir(); }},
            yaz_tam: (v) => {{ yazdir(String(v)); satirBitir(); }},
            yaz_ondalik: (v) => {{ yazdir(String(v).replace(".", ",")); satirBitir(); }},
            yaz_mantik: (v) => {{ yazdir(v ? "doğru" : "yanlış"); satirBitir(); }},
            yaz_satir_sonu: () => satirBitir(),
            hata: (ptr, len) => {{ throw new Error("KADİR Wasm Hatası: " + okuMetin(ptr, len)); }},
        }},
    }};

    const resp = await fetch(wasmYolu);
    const bytes = await resp.arrayBuffer();
    const {{ instance }} = await WebAssembly.instantiate(bytes, imports);
    bellek = instance.exports.bellek;
    instance.exports.ana();
    if (satirTampon.length > 0) satirBitir();
    return ciktiSatirlari;
}}
"#
    );

    let stem = wasm_filename.trim_end_matches(".wasm");
    let html_template = format!(
        r#"<!DOCTYPE html>
<html lang="tr">
<head>
  <meta charset="UTF-8" />
  <title>KADİR WebAssembly Uygulaması</title>
</head>
<body>
  <h1>KADİR WebAssembly Çıktısı</h1>
  <pre id="cikti"></pre>
  <script type="module">
    import {{ kadirCalistir }} from "./{stem}.js";
    kadirCalistir("{wasm_filename}", document.getElementById("cikti"));
  </script>
</body>
</html>
"#
    );

    Ok(WasmEmit {
        wasm_bytes,
        js_bridge,
        html_template,
    })
}

fn wasm_val_ty(t: Ty) -> ValType {
    match t {
        Ty::I64 | Ty::Str => ValType::I64,
        Ty::F64 => ValType::F64,
        Ty::Bool => ValType::I32,
        Ty::List { .. }
        | Ty::Dict { .. }
        | Ty::Json
        | Ty::HttpResp
        | Ty::Record(_)
        | Ty::Enum(_)
        | Ty::Func
        | Ty::EnvPtr => ValType::I64,
    }
}

fn emit_wasm_inst(
    f: &mut Function,
    inst: &Inst,
    reg_base: u32,
    str_locs: &[(u32, u32)],
    reg_tys: &[Ty],
) -> Result<(), String> {
    let r = |reg: kadir_ir::Reg| reg_base + reg.0;
    match inst {
        Inst::ConstI { dst, v } => {
            f.instruction(&WInst::I64Const(*v));
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::ConstF { dst, v } => {
            f.instruction(&WInst::F64Const((*v).into()));
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::ConstB { dst, v } => {
            f.instruction(&WInst::I32Const(i32::from(*v)));
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::ConstStr { dst, id } => {
            let (off, len) = str_locs[id.0 as usize];
            let packed = ((off as u64) << 32) | (len as u64);
            f.instruction(&WInst::I64Const(packed as i64));
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::Load { dst, local } => {
            f.instruction(&WInst::LocalGet(local.0));
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::Store { local, src } => {
            f.instruction(&WInst::LocalGet(r(*src)));
            f.instruction(&WInst::LocalSet(local.0));
        }
        Inst::Bin {
            dst,
            op,
            a,
            b,
            line: _,
        } => {
            f.instruction(&WInst::LocalGet(r(*a)));
            f.instruction(&WInst::LocalGet(r(*b)));
            match op {
                BinKind::IAdd => f.instruction(&WInst::I64Add),
                BinKind::ISub => f.instruction(&WInst::I64Sub),
                BinKind::IMul => f.instruction(&WInst::I64Mul),
                BinKind::IFloorDiv => f.instruction(&WInst::I64DivS),
                BinKind::IRem => f.instruction(&WInst::I64RemS),
                BinKind::FAdd => f.instruction(&WInst::F64Add),
                BinKind::FSub => f.instruction(&WInst::F64Sub),
                BinKind::FMul => f.instruction(&WInst::F64Mul),
                BinKind::FDiv => f.instruction(&WInst::F64Div),
            };
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::INeg { dst, a, .. } => {
            f.instruction(&WInst::I64Const(0));
            f.instruction(&WInst::LocalGet(r(*a)));
            f.instruction(&WInst::I64Sub);
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::FNeg { dst, a } => {
            f.instruction(&WInst::LocalGet(r(*a)));
            f.instruction(&WInst::F64Neg);
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::IToF { dst, a } => {
            f.instruction(&WInst::LocalGet(r(*a)));
            f.instruction(&WInst::F64ConvertI64S);
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::Not { dst, a } => {
            f.instruction(&WInst::LocalGet(r(*a)));
            f.instruction(&WInst::I32Eqz);
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::Cmp { dst, op, ty, a, b } => {
            f.instruction(&WInst::LocalGet(r(*a)));
            f.instruction(&WInst::LocalGet(r(*b)));
            match ty {
                Ty::I64 => match op {
                    CmpKind::Eq => f.instruction(&WInst::I64Eq),
                    CmpKind::Ne => f.instruction(&WInst::I64Ne),
                    CmpKind::Lt => f.instruction(&WInst::I64LtS),
                    CmpKind::Le => f.instruction(&WInst::I64LeS),
                    CmpKind::Gt => f.instruction(&WInst::I64GtS),
                    CmpKind::Ge => f.instruction(&WInst::I64GeS),
                },
                Ty::F64 => match op {
                    CmpKind::Eq => f.instruction(&WInst::F64Eq),
                    CmpKind::Ne => f.instruction(&WInst::F64Ne),
                    CmpKind::Lt => f.instruction(&WInst::F64Lt),
                    CmpKind::Le => f.instruction(&WInst::F64Le),
                    CmpKind::Gt => f.instruction(&WInst::F64Gt),
                    CmpKind::Ge => f.instruction(&WInst::F64Ge),
                },
                Ty::Bool => match op {
                    CmpKind::Eq => f.instruction(&WInst::I32Eq),
                    CmpKind::Ne => f.instruction(&WInst::I32Ne),
                    _ => f.instruction(&WInst::I32Eq),
                },
                _ => {
                    return Err(
                        "Wasm arka ucu bu türde karşılaştırmayı henüz desteklemiyor.".into(),
                    );
                }
            };
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::Print { ty, src } | Inst::PrintPart { ty, src } => {
            match ty {
                Ty::Str => {
                    // packed i64: (ptr << 32) | len
                    f.instruction(&WInst::LocalGet(r(*src)));
                    f.instruction(&WInst::I64Const(32));
                    f.instruction(&WInst::I64ShrU);
                    f.instruction(&WInst::I32WrapI64);
                    f.instruction(&WInst::LocalGet(r(*src)));
                    f.instruction(&WInst::I32WrapI64);
                    f.instruction(&WInst::Call(0));
                }
                Ty::I64 => {
                    f.instruction(&WInst::LocalGet(r(*src)));
                    f.instruction(&WInst::Call(1));
                }
                Ty::F64 => {
                    f.instruction(&WInst::LocalGet(r(*src)));
                    f.instruction(&WInst::Call(2));
                }
                Ty::Bool => {
                    f.instruction(&WInst::LocalGet(r(*src)));
                    f.instruction(&WInst::Call(3));
                }
                _ => return Err("Wasm arka ucu bu türde yazdırmayı henüz desteklemiyor.".into()),
            }
        }
        Inst::PrintNewline => {
            f.instruction(&WInst::Call(4));
        }
        Inst::CheckErr { dst } => {
            f.instruction(&WInst::I32Const(0));
            f.instruction(&WInst::LocalSet(r(*dst)));
        }
        Inst::PrintErrAndExit
        | Inst::Retain { .. }
        | Inst::ReleaseVal { .. }
        | Inst::ReleaseLocal { .. } => {}
        _ => {
            let _ = (
                reg_tys,
                MemArg {
                    offset: 0,
                    align: 0,
                    memory_index: 0,
                },
            );
            return Err("Wasm arka ucu temel programlama (değişken, matematik, koşul, döngü, çıktı) kapsamını destekler; bu komut henüz Wasm'a indirilmedi.".into());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wasm_merhaba_uretimi_ve_dogrulama() {
        let ir = IrModule {
            strings: vec!["Merhaba KADİR!".to_string()],
            funcs: vec![],
            main: kadir_ir::Func {
                name: "ana".to_string(),
                params: vec![],
                ret: None,
                closure_env: vec![],
                locals: vec![],
                regs: vec![Ty::Str],
                blocks: vec![kadir_ir::Block {
                    insts: vec![
                        Inst::ConstStr {
                            dst: kadir_ir::Reg(0),
                            id: kadir_ir::StrId(0),
                        },
                        Inst::Print {
                            ty: Ty::Str,
                            src: kadir_ir::Reg(0),
                        },
                    ],
                    term: Term::Return,
                }],
            },
        };
        let res = emit_wasm(&ir, "merhaba.wasm").unwrap();
        assert!(res.wasm_bytes.starts_with(b"\0asm"));
        assert!(res.js_bridge.contains("WebAssembly.instantiate"));
        assert!(res.html_template.contains("merhaba.js"));
    }
}
