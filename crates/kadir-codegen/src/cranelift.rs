//! Cranelift (=0.139.0) arka ucu.

use crate::Backend;
use cranelift_codegen::Context;
use cranelift_codegen::ir::condcodes::{FloatCC, IntCC};
use cranelift_codegen::ir::{
    AbiParam, Block as ClBlock, BlockArg, InstBuilder, MemFlagsData, StackSlotData, StackSlotKind,
    TrapCode, Type as ClType, Value, types,
};
use cranelift_codegen::isa;
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_module::{
    DataDescription, DataId, FuncId, Linkage, Module as ClModule, default_libcall_names,
};
use cranelift_object::{ObjectBuilder, ObjectModule};
use kadir_ir::{BinKind, CmpKind, Inst, Module, Term, Ty};
use kadir_runtime::abi::{KOD_NEGATIF_TEKRAR, KOD_SIFIRA_BOLME, KOD_TASMA, RC_OLUMSUZ, TUR_METIN};
use target_lexicon::Triple;

pub struct CraneliftBackend;

impl Backend for CraneliftBackend {
    fn name(&self) -> &'static str {
        "cranelift"
    }

    fn emit_object(&self, module: &Module, target: &Triple) -> Result<Vec<u8>, String> {
        let mut fb = settings::builder();
        fb.set("is_pic", "true").map_err(|e| e.to_string())?;
        fb.set("opt_level", "speed").map_err(|e| e.to_string())?;
        let isa = isa::lookup(target.clone())
            .map_err(|e| format!("Hedef mimari desteklenmiyor ({target}): {e}"))?
            .finish(settings::Flags::new(fb))
            .map_err(|e| e.to_string())?;

        let ptr = isa.pointer_type();
        let cc = isa.default_call_conv();
        let fcfg = isa.frontend_config();
        let mut obj = ObjectModule::new(
            ObjectBuilder::new(isa, "kadir_program", default_libcall_names())
                .map_err(|e| e.to_string())?,
        );

        let rt = RuntimeFuncs::declare(&mut obj, ptr, cc)?;
        let str_datas = emit_strings(&mut obj, &module.strings, ptr)?;

        let mut user_funcs = Vec::with_capacity(module.funcs.len());
        for f in &module.funcs {
            let mut sig = obj.make_signature();
            sig.call_conv = cc;
            sig.params = f
                .params
                .iter()
                .map(|t| AbiParam::new(cl_ty(*t, ptr)))
                .collect();
            if let Some(rt_ty) = f.ret {
                sig.returns = vec![AbiParam::new(cl_ty(rt_ty, ptr))];
            }
            let fid = obj
                .declare_function(&f.name, Linkage::Local, &sig)
                .map_err(|e| e.to_string())?;
            user_funcs.push((fid, sig));
        }

        let mut ctx = Context::new();
        let mut fctx = FunctionBuilderContext::new();
        for (idx, f) in module.funcs.iter().enumerate() {
            let (fid, sig) = &user_funcs[idx];
            ctx.clear();
            ctx.func.signature = sig.clone();
            {
                let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
                emit_func(&mut obj, b, f, &rt, &str_datas, &user_funcs, ptr, fcfg)?;
            }
            obj.define_function(*fid, &mut ctx)
                .map_err(|e| e.to_string())?;
        }

        let mut ana_sig = obj.make_signature();
        ana_sig.call_conv = cc;
        let ana_id = obj
            .declare_function(&module.main.name, Linkage::Local, &ana_sig)
            .map_err(|e| e.to_string())?;

        ctx.clear();
        ctx.func.signature = ana_sig;
        {
            let b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
            emit_func(
                &mut obj,
                b,
                &module.main,
                &rt,
                &str_datas,
                &user_funcs,
                ptr,
                fcfg,
            )?;
        }
        obj.define_function(ana_id, &mut ctx)
            .map_err(|e| e.to_string())?;

        let mut main_sig = obj.make_signature();
        main_sig.call_conv = cc;
        main_sig.returns = vec![AbiParam::new(types::I32)];
        let main_id = obj
            .declare_function("main", Linkage::Export, &main_sig)
            .map_err(|e| e.to_string())?;

        ctx.clear();
        ctx.func.signature = main_sig;
        {
            let mut b = FunctionBuilder::new(&mut ctx.func, &mut fctx);
            let blk = b.create_block();
            b.switch_to_block(blk);
            let f_baslat = obj.declare_func_in_func(rt.baslat, b.func);
            let f_ana = obj.declare_func_in_func(ana_id, b.func);
            let f_bitir = obj.declare_func_in_func(rt.bitir, b.func);
            b.ins().call(f_baslat, &[]);
            b.ins().call(f_ana, &[]);
            let call = b.ins().call(f_bitir, &[]);
            let rc = b.inst_results(call)[0];
            b.ins().return_(&[rc]);
            b.seal_all_blocks();
            b.finalize(fcfg);
        }
        obj.define_function(main_id, &mut ctx)
            .map_err(|e| e.to_string())?;

        let product = obj.finish();
        product
            .emit()
            .map_err(|e| format!("Nesne dosyası üretilemedi: {e}"))
    }
}

struct RuntimeFuncs {
    baslat: FuncId,
    bitir: FuncId,
    yaz_metin: FuncId,
    yaz_tam: FuncId,
    yaz_ondalik: FuncId,
    yaz_mantik: FuncId,
    yaz_liste: FuncId,
    yaz_sozluk: FuncId,
    yaz_parca_metin: FuncId,
    yaz_parca_tam: FuncId,
    yaz_parca_ondalik: FuncId,
    yaz_parca_mantik: FuncId,
    yaz_parca_liste: FuncId,
    yaz_parca_sozluk: FuncId,
    yaz_satir_sonu: FuncId,
    nesne_retain: FuncId,
    nesne_release: FuncId,
    nesne_esit: FuncId,
    liste_yeni_bicimli: FuncId,
    liste_uzunluk: FuncId,
    liste_ekle: FuncId,
    liste_al: FuncId,
    liste_ayarla: FuncId,
    liste_cikar_sira: FuncId,
    liste_cikar_deger: FuncId,
    liste_var_mi: FuncId,
    liste_sirala: FuncId,
    liste_bosalt: FuncId,
    sozluk_yeni: FuncId,
    sozluk_uzunluk: FuncId,
    sozluk_al: FuncId,
    sozluk_ayarla: FuncId,
    sozluk_var_mi: FuncId,
    sozluk_cikar: FuncId,
    sozluk_anahtar_al: FuncId,
    sozluk_deger_al: FuncId,
    sor_metin: FuncId,
    sor_tam: FuncId,
    sor_ondalik: FuncId,
    sor_mantik: FuncId,
    hata: FuncId,
    hata_var_mi: FuncId,
    hata_al: FuncId,
    hata_yaz_cik: FuncId,
    derinlik_artir: FuncId,
    derinlik_azalt: FuncId,
    dosya_oku: FuncId,
    dosya_yaz: FuncId,
    dosya_ekle: FuncId,
    dosya_sil: FuncId,
    dosya_kopyala: FuncId,
    dosya_adlandir: FuncId,
    klasor_olustur: FuncId,
    klasor_sil: FuncId,
    klasor_listele: FuncId,
    metin_uzunluk: FuncId,
    metin_karakter: FuncId,
    metin_parca: FuncId,
    metin_buyut: FuncId,
    metin_kucult: FuncId,
    metin_kirp: FuncId,
    metin_birlestir: FuncId,
    metin_iceriyor_mu: FuncId,
    metin_basliyor_mu: FuncId,
    metin_bitiyor_mu: FuncId,
    metin_degistir: FuncId,
    metin_bol: FuncId,
    su_anki_tarih: FuncId,
    su_anki_saat: FuncId,
    zaman_dilimi: FuncId,
    sure_ms: FuncId,
    tarihe_gun_ekle: FuncId,
    saate_saat_ekle: FuncId,
    tarih_farki_gun: FuncId,
    yaz_json: FuncId,
    yaz_parca_json: FuncId,
    json_coz: FuncId,
    json_gecerli_mi: FuncId,
    json_bos_nesne: FuncId,
    json_bos_dizi: FuncId,
    json_metne: FuncId,
    json_alan_al: FuncId,
    json_dizi_al: FuncId,
    json_alan_ayarla: FuncId,
    json_dizi_ekle: FuncId,
    json_alan_cikar: FuncId,
    json_uzunluk: FuncId,
    json_var_mi: FuncId,
    http_istek: FuncId,
    http_durum: FuncId,
    http_icerik: FuncId,
    sunucu_yeni: FuncId,
    sunucu_rota_ekle: FuncId,
    istek_yanit_gonder: FuncId,
    istek_govde: FuncId,
    istek_yol: FuncId,
    sunucu_baslat_ap: FuncId,
    sunucu_baslat_bekle: FuncId,
    sunucu_durdur: FuncId,
    ws_baglan: FuncId,
    ws_gonder: FuncId,
    ws_al: FuncId,
    ws_kapat: FuncId,
    db_baglan: FuncId,
    db_calistir: FuncId,
    db_sorgula: FuncId,
    db_islem_baslat: FuncId,
    db_islem_onayla: FuncId,
    db_islem_geri_al: FuncId,
    db_kapat: FuncId,
    gui_baslat: FuncId,
    gui_pencere: FuncId,
    gui_yazi: FuncId,
    gui_dugme: FuncId,
    gui_metin_alani: FuncId,
    gui_metin_oku: FuncId,
    gui_onay: FuncId,
    gui_mesaj: FuncId,
    gui_yasam: FuncId,
    gui_goster: FuncId,
    oyun_yeni: FuncId,
    oyun_pencere: FuncId,
    oyun_kare: FuncId,
    oyun_varlik: FuncId,
    oyun_tasi: FuncId,
    oyun_ciz: FuncId,
    oyun_temizle: FuncId,
    oyun_metin: FuncId,
    oyun_tus: FuncId,
    oyun_carpis: FuncId,
    oyun_sure: FuncId,
    oyun_ses: FuncId,
    oyun_baslat: FuncId,
    oyun_durdur: FuncId,
    kayit_yeni: FuncId,
    kayit_alan_al: FuncId,
    kayit_alan_yaz: FuncId,
    kayit_benzersiz: FuncId,
    kayit_alt_ac: FuncId,
    durum_yeni: FuncId,
    durum_alan_al: FuncId,
    durum_alan_yaz: FuncId,
    yaz_durum: FuncId,
    yaz_parca_durum: FuncId,
    kapama_yeni: FuncId,
}

impl RuntimeFuncs {
    fn declare(
        obj: &mut ObjectModule,
        ptr: ClType,
        cc: cranelift_codegen::isa::CallConv,
    ) -> Result<Self, String> {
        let mut decl =
            |name: &str, params: Vec<ClType>, ret: Option<ClType>| -> Result<FuncId, String> {
                let mut sig = obj.make_signature();
                sig.call_conv = cc;
                sig.params = params.into_iter().map(AbiParam::new).collect();
                if let Some(r) = ret {
                    sig.returns = vec![AbiParam::new(r)];
                }
                obj.declare_function(name, Linkage::Import, &sig)
                    .map_err(|e| e.to_string())
            };
        Ok(Self {
            baslat: decl("kadir_baslat", vec![], None)?,
            bitir: decl("kadir_bitir", vec![], Some(types::I32))?,
            yaz_metin: decl("kadir_yaz_metin", vec![ptr], None)?,
            yaz_tam: decl("kadir_yaz_tam", vec![types::I64], None)?,
            yaz_ondalik: decl("kadir_yaz_ondalik", vec![types::F64], None)?,
            yaz_mantik: decl("kadir_yaz_mantik", vec![types::I8], None)?,
            yaz_liste: decl("kadir_yaz_liste", vec![ptr, types::I8], None)?,
            yaz_sozluk: decl("kadir_yaz_sozluk", vec![ptr], None)?,
            yaz_parca_metin: decl("kadir_yaz_parca_metin", vec![ptr], None)?,
            yaz_parca_tam: decl("kadir_yaz_parca_tam", vec![types::I64], None)?,
            yaz_parca_ondalik: decl("kadir_yaz_parca_ondalik", vec![types::F64], None)?,
            yaz_parca_mantik: decl("kadir_yaz_parca_mantik", vec![types::I8], None)?,
            yaz_parca_liste: decl("kadir_yaz_parca_liste", vec![ptr, types::I8], None)?,
            yaz_parca_sozluk: decl("kadir_yaz_parca_sozluk", vec![ptr], None)?,
            yaz_satir_sonu: decl("kadir_yaz_satir_sonu", vec![], None)?,
            nesne_retain: decl("kadir_nesne_retain", vec![ptr], None)?,
            nesne_release: decl("kadir_nesne_release", vec![ptr], None)?,
            nesne_esit: decl("kadir_nesne_esit", vec![ptr, ptr], Some(types::I8))?,
            liste_yeni_bicimli: decl(
                "kadir_liste_yeni_bicimli",
                vec![types::I8, types::I8],
                Some(ptr),
            )?,
            liste_uzunluk: decl("kadir_liste_uzunluk", vec![ptr], Some(types::I64))?,
            liste_ekle: decl("kadir_liste_ekle", vec![ptr, types::I64], None)?,
            liste_al: decl(
                "kadir_liste_al",
                vec![ptr, types::I64, types::I32],
                Some(types::I64),
            )?,
            liste_ayarla: decl(
                "kadir_liste_ayarla",
                vec![ptr, types::I64, types::I64, types::I32],
                None,
            )?,
            liste_cikar_sira: decl(
                "kadir_liste_cikar_sira",
                vec![ptr, types::I64, types::I32],
                None,
            )?,
            liste_cikar_deger: decl(
                "kadir_liste_cikar_deger",
                vec![ptr, types::I64, types::I32],
                None,
            )?,
            liste_var_mi: decl("kadir_liste_var_mi", vec![ptr, types::I64], Some(types::I8))?,
            liste_sirala: decl("kadir_liste_sirala", vec![ptr, types::I8, types::I8], None)?,
            liste_bosalt: decl("kadir_liste_bosalt", vec![ptr], None)?,
            sozluk_yeni: decl(
                "kadir_sozluk_yeni",
                vec![types::I8, types::I8, types::I8, types::I8],
                Some(ptr),
            )?,
            sozluk_uzunluk: decl("kadir_sozluk_uzunluk", vec![ptr], Some(types::I64))?,
            sozluk_al: decl(
                "kadir_sozluk_al",
                vec![ptr, types::I64, types::I32],
                Some(types::I64),
            )?,
            sozluk_ayarla: decl(
                "kadir_sozluk_ayarla",
                vec![ptr, types::I64, types::I64],
                None,
            )?,
            sozluk_var_mi: decl(
                "kadir_sozluk_var_mi",
                vec![ptr, types::I64],
                Some(types::I8),
            )?,
            sozluk_cikar: decl(
                "kadir_sozluk_cikar",
                vec![ptr, types::I64, types::I32],
                None,
            )?,
            sozluk_anahtar_al: decl(
                "kadir_sozluk_anahtar_al",
                vec![ptr, types::I64, types::I32],
                Some(types::I64),
            )?,
            sozluk_deger_al: decl(
                "kadir_sozluk_deger_al",
                vec![ptr, types::I64, types::I32],
                Some(types::I64),
            )?,
            sor_metin: decl("kadir_sor_metin", vec![ptr, types::I32], Some(ptr))?,
            sor_tam: decl(
                "kadir_sor_tam",
                vec![ptr, ptr, types::I32],
                Some(types::I64),
            )?,
            sor_ondalik: decl(
                "kadir_sor_ondalik",
                vec![ptr, ptr, types::I32],
                Some(types::F64),
            )?,
            sor_mantik: decl(
                "kadir_sor_mantik",
                vec![ptr, ptr, types::I32],
                Some(types::I8),
            )?,
            hata: decl("kadir_hata", vec![types::I32, types::I32], None)?,
            hata_var_mi: decl("kadir_hata_var_mi", vec![], Some(types::I8))?,
            hata_al: decl("kadir_hata_al_ve_temizle", vec![], Some(ptr))?,
            hata_yaz_cik: decl("kadir_hata_yazdir_ve_cik", vec![], None)?,
            derinlik_artir: decl("kadir_derinlik_artir", vec![types::I32], None)?,
            derinlik_azalt: decl("kadir_derinlik_azalt", vec![], None)?,
            dosya_oku: decl("kadir_dosya_oku", vec![ptr, types::I32], Some(ptr))?,
            dosya_yaz: decl("kadir_dosya_yaz", vec![ptr, ptr, types::I32], None)?,
            dosya_ekle: decl("kadir_dosya_ekle", vec![ptr, ptr, types::I32], None)?,
            dosya_sil: decl("kadir_dosya_sil", vec![ptr, types::I32], None)?,
            dosya_kopyala: decl("kadir_dosya_kopyala", vec![ptr, ptr, types::I32], None)?,
            dosya_adlandir: decl("kadir_dosya_adlandir", vec![ptr, ptr, types::I32], None)?,
            klasor_olustur: decl("kadir_klasor_olustur", vec![ptr, types::I32], None)?,
            klasor_sil: decl("kadir_klasor_sil", vec![ptr, types::I32], None)?,
            klasor_listele: decl("kadir_klasor_listele", vec![ptr, types::I32], Some(ptr))?,
            metin_uzunluk: decl("kadir_metin_uzunluk", vec![ptr], Some(types::I64))?,
            metin_karakter: decl(
                "kadir_metin_karakter",
                vec![ptr, types::I64, types::I32],
                Some(ptr),
            )?,
            metin_parca: decl(
                "kadir_metin_parca",
                vec![ptr, types::I64, types::I64, types::I32],
                Some(ptr),
            )?,
            metin_buyut: decl("kadir_metin_buyut", vec![ptr], Some(ptr))?,
            metin_kucult: decl("kadir_metin_kucult", vec![ptr], Some(ptr))?,
            metin_kirp: decl("kadir_metin_kirp", vec![ptr], Some(ptr))?,
            metin_birlestir: decl("kadir_metin_birlestir", vec![ptr, ptr], Some(ptr))?,
            metin_iceriyor_mu: decl("kadir_metin_iceriyor_mu", vec![ptr, ptr], Some(types::I8))?,
            metin_basliyor_mu: decl("kadir_metin_basliyor_mu", vec![ptr, ptr], Some(types::I8))?,
            metin_bitiyor_mu: decl("kadir_metin_bitiyor_mu", vec![ptr, ptr], Some(types::I8))?,
            metin_degistir: decl("kadir_metin_degistir", vec![ptr, ptr, ptr], Some(ptr))?,
            metin_bol: decl("kadir_metin_bol", vec![ptr, ptr], Some(ptr))?,
            su_anki_tarih: decl("kadir_su_anki_tarih", vec![], Some(ptr))?,
            su_anki_saat: decl("kadir_su_anki_saat", vec![], Some(ptr))?,
            zaman_dilimi: decl("kadir_zaman_dilimi", vec![], Some(ptr))?,
            sure_ms: decl("kadir_sure_ms", vec![], Some(types::I64))?,
            tarihe_gun_ekle: decl(
                "kadir_tarihe_gun_ekle",
                vec![ptr, types::I64, types::I32],
                Some(ptr),
            )?,
            saate_saat_ekle: decl(
                "kadir_saate_saat_ekle",
                vec![ptr, types::I64, types::I32],
                Some(ptr),
            )?,
            tarih_farki_gun: decl(
                "kadir_tarih_farki_gun",
                vec![ptr, ptr, types::I32],
                Some(types::I64),
            )?,
            yaz_json: decl("kadir_yaz_json", vec![ptr], None)?,
            yaz_parca_json: decl("kadir_yaz_parca_json", vec![ptr], None)?,
            json_coz: decl("kadir_json_coz", vec![ptr, types::I32], Some(ptr))?,
            json_gecerli_mi: decl("kadir_json_gecerli_mi", vec![ptr], Some(types::I8))?,
            json_bos_nesne: decl("kadir_json_bos_nesne", vec![], Some(ptr))?,
            json_bos_dizi: decl("kadir_json_bos_dizi", vec![], Some(ptr))?,
            json_metne: decl("kadir_json_metne", vec![ptr], Some(ptr))?,
            json_alan_al: decl("kadir_json_alan_al", vec![ptr, ptr, types::I32], Some(ptr))?,
            json_dizi_al: decl(
                "kadir_json_dizi_al",
                vec![ptr, types::I64, types::I32],
                Some(ptr),
            )?,
            json_alan_ayarla: decl(
                "kadir_json_alan_ayarla",
                vec![ptr, ptr, types::I64, types::I8, types::I32],
                None,
            )?,
            json_dizi_ekle: decl(
                "kadir_json_dizi_ekle",
                vec![ptr, types::I64, types::I8, types::I32],
                None,
            )?,
            json_alan_cikar: decl("kadir_json_alan_cikar", vec![ptr, ptr, types::I32], None)?,
            json_uzunluk: decl("kadir_json_uzunluk", vec![ptr], Some(types::I64))?,
            json_var_mi: decl("kadir_json_var_mi", vec![ptr, ptr], Some(types::I8))?,
            http_istek: decl(
                "kadir_http_istek",
                vec![ptr, ptr, ptr, ptr, types::I32],
                Some(ptr),
            )?,
            http_durum: decl("kadir_http_durum", vec![ptr], Some(types::I64))?,
            http_icerik: decl("kadir_http_icerik", vec![ptr], Some(ptr))?,
            sunucu_yeni: decl("kadir_sunucu_yeni", vec![], Some(types::I64))?,
            sunucu_rota_ekle: decl(
                "kadir_sunucu_rota_ekle",
                vec![types::I64, ptr, ptr, ptr],
                None,
            )?,
            istek_yanit_gonder: decl(
                "kadir_istek_yanit_gonder",
                vec![types::I64, types::I64, ptr, ptr],
                None,
            )?,
            istek_govde: decl("kadir_istek_govde", vec![types::I64], Some(ptr))?,
            istek_yol: decl("kadir_istek_yol", vec![types::I64], Some(ptr))?,
            sunucu_baslat_ap: decl(
                "kadir_sunucu_baslat_arka_plan",
                vec![types::I64, types::I64, types::I32],
                Some(types::I64),
            )?,
            sunucu_baslat_bekle: decl(
                "kadir_sunucu_baslat_ve_bekle",
                vec![types::I64, types::I64, types::I32],
                None,
            )?,
            sunucu_durdur: decl("kadir_sunucu_durdur", vec![types::I64], None)?,
            ws_baglan: decl("kadir_ws_baglan", vec![ptr, types::I32], Some(types::I64))?,
            ws_gonder: decl("kadir_ws_gonder", vec![types::I64, ptr, types::I32], None)?,
            ws_al: decl("kadir_ws_al", vec![types::I64, types::I32], Some(ptr))?,
            ws_kapat: decl("kadir_ws_kapat", vec![types::I64], None)?,
            db_baglan: decl("kadir_db_baglan", vec![ptr, types::I32], Some(types::I64))?,
            db_calistir: decl(
                "kadir_db_calistir",
                vec![types::I64, ptr, ptr, types::I32],
                Some(types::I64),
            )?,
            db_sorgula: decl(
                "kadir_db_sorgula",
                vec![types::I64, ptr, ptr, types::I32],
                Some(ptr),
            )?,
            db_islem_baslat: decl("kadir_db_islem_baslat", vec![types::I64, types::I32], None)?,
            db_islem_onayla: decl("kadir_db_islem_onayla", vec![types::I64, types::I32], None)?,
            db_islem_geri_al: decl("kadir_db_islem_geri_al", vec![types::I64, types::I32], None)?,
            db_kapat: decl("kadir_db_kapat", vec![types::I64], None)?,
            gui_baslat: decl("kadir_gui_uygulama_baslat", vec![ptr], None)?,
            gui_pencere: decl(
                "kadir_gui_pencere_ayarla",
                vec![ptr, types::I64, types::I64],
                None,
            )?,
            gui_yazi: decl("kadir_gui_yazi_ekle", vec![ptr], None)?,
            gui_dugme: decl("kadir_gui_dugme_ekle", vec![ptr, ptr], None)?,
            gui_metin_alani: decl("kadir_gui_metin_alani_ekle", vec![ptr, ptr], None)?,
            gui_metin_oku: decl("kadir_gui_metin_alani_oku", vec![ptr], Some(ptr))?,
            gui_onay: decl("kadir_gui_onay_kutusu_ekle", vec![ptr], None)?,
            gui_mesaj: decl("kadir_gui_mesaj_goster", vec![ptr], None)?,
            gui_yasam: decl("kadir_gui_yasam_dongusu", vec![types::I8, ptr], None)?,
            gui_goster: decl("kadir_gui_goster", vec![], None)?,
            oyun_yeni: decl("kadir_oyun_yeni", vec![], None)?,
            oyun_pencere: decl(
                "kadir_oyun_pencere_ayarla",
                vec![ptr, types::I64, types::I64],
                None,
            )?,
            oyun_kare: decl("kadir_oyun_kare_ayarla", vec![ptr], None)?,
            oyun_varlik: decl(
                "kadir_oyun_varlik_olustur",
                vec![ptr, types::F64, types::F64, types::F64, types::F64, ptr],
                None,
            )?,
            oyun_tasi: decl(
                "kadir_oyun_varlik_tasi",
                vec![ptr, types::F64, types::F64],
                None,
            )?,
            oyun_ciz: decl("kadir_oyun_varlik_ciz", vec![ptr], None)?,
            oyun_temizle: decl("kadir_oyun_temizle", vec![ptr], None)?,
            oyun_metin: decl(
                "kadir_oyun_metin_ciz",
                vec![ptr, types::F64, types::F64, types::F64, ptr],
                None,
            )?,
            oyun_tus: decl("kadir_oyun_tus_basili_mi", vec![ptr], Some(types::I8))?,
            oyun_carpis: decl(
                "kadir_oyun_varlik_carpisiyor_mu",
                vec![ptr, ptr],
                Some(types::I8),
            )?,
            oyun_sure: decl("kadir_oyun_gecen_sure", vec![], Some(types::F64))?,
            oyun_ses: decl("kadir_oyun_ses_cal", vec![ptr], None)?,
            oyun_baslat: decl("kadir_oyun_baslat", vec![], None)?,
            oyun_durdur: decl("kadir_oyun_durdur", vec![], None)?,
            kayit_yeni: decl(
                "kadir_kayit_yeni",
                vec![types::I32, types::I32, ptr],
                Some(ptr),
            )?,
            kayit_alan_al: decl(
                "kadir_kayit_alan_al",
                vec![ptr, types::I32],
                Some(types::I64),
            )?,
            kayit_alan_yaz: decl(
                "kadir_kayit_alan_yaz",
                vec![ptr, types::I32, types::I64],
                Some(ptr),
            )?,
            kayit_benzersiz: decl("kadir_kayit_benzersiz", vec![ptr], Some(ptr))?,
            kayit_alt_ac: decl("kadir_kayit_alt_kayit_ac", vec![ptr, types::I32], Some(ptr))?,
            durum_yeni: decl(
                "kadir_durum_yeni",
                vec![types::I32, types::I16, types::I16, ptr],
                Some(ptr),
            )?,
            durum_alan_al: decl(
                "kadir_durum_alan_al",
                vec![ptr, types::I32],
                Some(types::I64),
            )?,
            durum_alan_yaz: decl(
                "kadir_durum_alan_yaz",
                vec![ptr, types::I32, types::I64],
                Some(ptr),
            )?,
            yaz_durum: decl("kadir_yaz_durum", vec![ptr], None)?,
            yaz_parca_durum: decl("kadir_yaz_parca_durum", vec![ptr], None)?,
            kapama_yeni: decl(
                "kadir_kapama_yeni",
                vec![ptr, types::I32, ptr, ptr],
                Some(ptr),
            )?,
        })
    }
}

fn emit_strings(
    obj: &mut ObjectModule,
    strings: &[String],
    ptr: ClType,
) -> Result<Vec<DataId>, String> {
    let mut ids = Vec::with_capacity(strings.len());
    let ptr_bytes = ptr.bytes();
    for (idx, s) in strings.iter().enumerate() {
        let raw_id = obj
            .declare_data(
                &format!(".kadir_str_bytes_{idx}"),
                Linkage::Local,
                false,
                false,
            )
            .map_err(|e| e.to_string())?;
        let mut raw_dd = DataDescription::new();
        raw_dd.define(s.as_bytes().to_vec().into_boxed_slice());
        obj.define_data(raw_id, &raw_dd)
            .map_err(|e| e.to_string())?;

        let hdr_id = obj
            .declare_data(
                &format!(".kadir_str_hdr_{idx}"),
                Linkage::Local,
                false,
                false,
            )
            .map_err(|e| e.to_string())?;
        let mut buf = Vec::with_capacity(16 + ptr_bytes as usize);
        buf.extend_from_slice(&RC_OLUMSUZ.to_le_bytes());
        buf.extend_from_slice(&TUR_METIN.to_le_bytes());
        buf.extend_from_slice(&(s.len() as u64).to_le_bytes());
        buf.resize(16 + ptr_bytes as usize, 0);

        let mut hdr_dd = DataDescription::new();
        hdr_dd.set_align(8);
        hdr_dd.define(buf.into_boxed_slice());
        let gv = obj.declare_data_in_data(raw_id, &mut hdr_dd);
        hdr_dd.write_data_addr(16, gv, 0);
        obj.define_data(hdr_id, &hdr_dd)
            .map_err(|e| e.to_string())?;
        ids.push(hdr_id);
    }
    Ok(ids)
}

fn cl_ty(t: Ty, ptr: ClType) -> ClType {
    match t {
        Ty::I64 => types::I64,
        Ty::F64 => types::F64,
        Ty::Bool => types::I8,
        Ty::Str
        | Ty::List { .. }
        | Ty::Dict { .. }
        | Ty::Json
        | Ty::HttpResp
        | Ty::Record(_)
        | Ty::Enum(_)
        | Ty::Func
        | Ty::EnvPtr => ptr,
    }
}

fn to_u64(b: &mut FunctionBuilder, v: Value, ty: Ty) -> Value {
    match ty {
        Ty::I64
        | Ty::Str
        | Ty::List { .. }
        | Ty::Dict { .. }
        | Ty::Json
        | Ty::HttpResp
        | Ty::Record(_)
        | Ty::Enum(_)
        | Ty::Func
        | Ty::EnvPtr => v,
        Ty::F64 => b.ins().bitcast(types::I64, MemFlagsData::new(), v),
        Ty::Bool => b.ins().uextend(types::I64, v),
    }
}

fn from_u64(b: &mut FunctionBuilder, v: Value, ty: Ty) -> Value {
    match ty {
        Ty::I64
        | Ty::Str
        | Ty::List { .. }
        | Ty::Dict { .. }
        | Ty::Json
        | Ty::HttpResp
        | Ty::Record(_)
        | Ty::Enum(_)
        | Ty::Func
        | Ty::EnvPtr => v,
        Ty::F64 => b.ins().bitcast(types::F64, MemFlagsData::new(), v),
        Ty::Bool => b.ins().ireduce(types::I8, v),
    }
}

#[allow(clippy::too_many_arguments)]
fn emit_func(
    obj: &mut ObjectModule,
    mut b: FunctionBuilder,
    func: &kadir_ir::Func,
    rt: &RuntimeFuncs,
    str_datas: &[DataId],
    user_funcs: &[(FuncId, cranelift_codegen::ir::Signature)],
    ptr: ClType,
    fcfg: cranelift_codegen::isa::TargetFrontendConfig,
) -> Result<(), String> {
    let f_yaz_metin = obj.declare_func_in_func(rt.yaz_metin, b.func);
    let f_yaz_tam = obj.declare_func_in_func(rt.yaz_tam, b.func);
    let f_yaz_ondalik = obj.declare_func_in_func(rt.yaz_ondalik, b.func);
    let f_yaz_mantik = obj.declare_func_in_func(rt.yaz_mantik, b.func);
    let f_yaz_liste = obj.declare_func_in_func(rt.yaz_liste, b.func);
    let f_yaz_sozluk = obj.declare_func_in_func(rt.yaz_sozluk, b.func);
    let f_yaz_parca_metin = obj.declare_func_in_func(rt.yaz_parca_metin, b.func);
    let f_yaz_parca_tam = obj.declare_func_in_func(rt.yaz_parca_tam, b.func);
    let f_yaz_parca_ondalik = obj.declare_func_in_func(rt.yaz_parca_ondalik, b.func);
    let f_yaz_parca_mantik = obj.declare_func_in_func(rt.yaz_parca_mantik, b.func);
    let f_yaz_parca_liste = obj.declare_func_in_func(rt.yaz_parca_liste, b.func);
    let f_yaz_parca_sozluk = obj.declare_func_in_func(rt.yaz_parca_sozluk, b.func);
    let f_yaz_satir_sonu = obj.declare_func_in_func(rt.yaz_satir_sonu, b.func);
    let f_retain = obj.declare_func_in_func(rt.nesne_retain, b.func);
    let f_release = obj.declare_func_in_func(rt.nesne_release, b.func);
    let f_esit = obj.declare_func_in_func(rt.nesne_esit, b.func);
    let f_liste_yeni = obj.declare_func_in_func(rt.liste_yeni_bicimli, b.func);
    let f_liste_uzunluk = obj.declare_func_in_func(rt.liste_uzunluk, b.func);
    let f_liste_ekle = obj.declare_func_in_func(rt.liste_ekle, b.func);
    let f_liste_al = obj.declare_func_in_func(rt.liste_al, b.func);
    let f_liste_ayarla = obj.declare_func_in_func(rt.liste_ayarla, b.func);
    let f_liste_cikar_sira = obj.declare_func_in_func(rt.liste_cikar_sira, b.func);
    let f_liste_cikar_deger = obj.declare_func_in_func(rt.liste_cikar_deger, b.func);
    let f_liste_var_mi = obj.declare_func_in_func(rt.liste_var_mi, b.func);
    let f_liste_sirala = obj.declare_func_in_func(rt.liste_sirala, b.func);
    let f_liste_bosalt = obj.declare_func_in_func(rt.liste_bosalt, b.func);
    let f_sozluk_yeni = obj.declare_func_in_func(rt.sozluk_yeni, b.func);
    let f_sozluk_uzunluk = obj.declare_func_in_func(rt.sozluk_uzunluk, b.func);
    let f_sozluk_al = obj.declare_func_in_func(rt.sozluk_al, b.func);
    let f_sozluk_ayarla = obj.declare_func_in_func(rt.sozluk_ayarla, b.func);
    let f_sozluk_var_mi = obj.declare_func_in_func(rt.sozluk_var_mi, b.func);
    let f_sozluk_cikar = obj.declare_func_in_func(rt.sozluk_cikar, b.func);
    let f_sozluk_anahtar_al = obj.declare_func_in_func(rt.sozluk_anahtar_al, b.func);
    let f_sozluk_deger_al = obj.declare_func_in_func(rt.sozluk_deger_al, b.func);
    let f_sor_metin = obj.declare_func_in_func(rt.sor_metin, b.func);
    let f_sor_tam = obj.declare_func_in_func(rt.sor_tam, b.func);
    let f_sor_ondalik = obj.declare_func_in_func(rt.sor_ondalik, b.func);
    let f_sor_mantik = obj.declare_func_in_func(rt.sor_mantik, b.func);
    let f_hata = obj.declare_func_in_func(rt.hata, b.func);
    let f_hata_var_mi = obj.declare_func_in_func(rt.hata_var_mi, b.func);
    let f_hata_al = obj.declare_func_in_func(rt.hata_al, b.func);
    let f_hata_yaz_cik = obj.declare_func_in_func(rt.hata_yaz_cik, b.func);
    let f_derinlik_artir = obj.declare_func_in_func(rt.derinlik_artir, b.func);
    let f_derinlik_azalt = obj.declare_func_in_func(rt.derinlik_azalt, b.func);
    let f_dosya_oku = obj.declare_func_in_func(rt.dosya_oku, b.func);
    let f_dosya_yaz = obj.declare_func_in_func(rt.dosya_yaz, b.func);
    let f_dosya_ekle = obj.declare_func_in_func(rt.dosya_ekle, b.func);
    let f_dosya_sil = obj.declare_func_in_func(rt.dosya_sil, b.func);
    let f_dosya_kopyala = obj.declare_func_in_func(rt.dosya_kopyala, b.func);
    let f_dosya_adlandir = obj.declare_func_in_func(rt.dosya_adlandir, b.func);
    let f_klasor_olustur = obj.declare_func_in_func(rt.klasor_olustur, b.func);
    let f_klasor_sil = obj.declare_func_in_func(rt.klasor_sil, b.func);
    let f_klasor_listele = obj.declare_func_in_func(rt.klasor_listele, b.func);
    let f_metin_uzunluk = obj.declare_func_in_func(rt.metin_uzunluk, b.func);
    let f_metin_karakter = obj.declare_func_in_func(rt.metin_karakter, b.func);
    let f_metin_parca = obj.declare_func_in_func(rt.metin_parca, b.func);
    let f_metin_buyut = obj.declare_func_in_func(rt.metin_buyut, b.func);
    let f_metin_kucult = obj.declare_func_in_func(rt.metin_kucult, b.func);
    let f_metin_kirp = obj.declare_func_in_func(rt.metin_kirp, b.func);
    let f_metin_birlestir = obj.declare_func_in_func(rt.metin_birlestir, b.func);
    let f_metin_iceriyor_mu = obj.declare_func_in_func(rt.metin_iceriyor_mu, b.func);
    let f_metin_basliyor_mu = obj.declare_func_in_func(rt.metin_basliyor_mu, b.func);
    let f_metin_bitiyor_mu = obj.declare_func_in_func(rt.metin_bitiyor_mu, b.func);
    let f_metin_degistir = obj.declare_func_in_func(rt.metin_degistir, b.func);
    let f_metin_bol = obj.declare_func_in_func(rt.metin_bol, b.func);
    let f_su_anki_tarih = obj.declare_func_in_func(rt.su_anki_tarih, b.func);
    let f_su_anki_saat = obj.declare_func_in_func(rt.su_anki_saat, b.func);
    let f_zaman_dilimi = obj.declare_func_in_func(rt.zaman_dilimi, b.func);
    let f_sure_ms = obj.declare_func_in_func(rt.sure_ms, b.func);
    let f_tarihe_gun_ekle = obj.declare_func_in_func(rt.tarihe_gun_ekle, b.func);
    let f_saate_saat_ekle = obj.declare_func_in_func(rt.saate_saat_ekle, b.func);
    let f_tarih_farki_gun = obj.declare_func_in_func(rt.tarih_farki_gun, b.func);
    let f_yaz_json = obj.declare_func_in_func(rt.yaz_json, b.func);
    let f_yaz_parca_json = obj.declare_func_in_func(rt.yaz_parca_json, b.func);
    let f_json_coz = obj.declare_func_in_func(rt.json_coz, b.func);
    let f_json_gecerli_mi = obj.declare_func_in_func(rt.json_gecerli_mi, b.func);
    let f_json_bos_nesne = obj.declare_func_in_func(rt.json_bos_nesne, b.func);
    let f_json_bos_dizi = obj.declare_func_in_func(rt.json_bos_dizi, b.func);
    let f_json_metne = obj.declare_func_in_func(rt.json_metne, b.func);
    let f_json_alan_al = obj.declare_func_in_func(rt.json_alan_al, b.func);
    let f_json_dizi_al = obj.declare_func_in_func(rt.json_dizi_al, b.func);
    let f_json_alan_ayarla = obj.declare_func_in_func(rt.json_alan_ayarla, b.func);
    let f_json_dizi_ekle = obj.declare_func_in_func(rt.json_dizi_ekle, b.func);
    let f_json_alan_cikar = obj.declare_func_in_func(rt.json_alan_cikar, b.func);
    let f_json_uzunluk = obj.declare_func_in_func(rt.json_uzunluk, b.func);
    let f_json_var_mi = obj.declare_func_in_func(rt.json_var_mi, b.func);
    let f_http_istek = obj.declare_func_in_func(rt.http_istek, b.func);
    let f_http_durum = obj.declare_func_in_func(rt.http_durum, b.func);
    let f_http_icerik = obj.declare_func_in_func(rt.http_icerik, b.func);
    let f_sunucu_yeni = obj.declare_func_in_func(rt.sunucu_yeni, b.func);
    let f_sunucu_rota_ekle = obj.declare_func_in_func(rt.sunucu_rota_ekle, b.func);
    let f_istek_yanit_gonder = obj.declare_func_in_func(rt.istek_yanit_gonder, b.func);
    let f_istek_govde = obj.declare_func_in_func(rt.istek_govde, b.func);
    let f_istek_yol = obj.declare_func_in_func(rt.istek_yol, b.func);
    let f_sunucu_baslat_ap = obj.declare_func_in_func(rt.sunucu_baslat_ap, b.func);
    let f_sunucu_baslat_bekle = obj.declare_func_in_func(rt.sunucu_baslat_bekle, b.func);
    let f_sunucu_durdur = obj.declare_func_in_func(rt.sunucu_durdur, b.func);
    let f_ws_baglan = obj.declare_func_in_func(rt.ws_baglan, b.func);
    let f_ws_gonder = obj.declare_func_in_func(rt.ws_gonder, b.func);
    let f_ws_al = obj.declare_func_in_func(rt.ws_al, b.func);
    let f_ws_kapat = obj.declare_func_in_func(rt.ws_kapat, b.func);
    let f_db_baglan = obj.declare_func_in_func(rt.db_baglan, b.func);
    let f_db_calistir = obj.declare_func_in_func(rt.db_calistir, b.func);
    let f_db_sorgula = obj.declare_func_in_func(rt.db_sorgula, b.func);
    let f_db_islem_baslat = obj.declare_func_in_func(rt.db_islem_baslat, b.func);
    let f_db_islem_onayla = obj.declare_func_in_func(rt.db_islem_onayla, b.func);
    let f_db_islem_geri_al = obj.declare_func_in_func(rt.db_islem_geri_al, b.func);
    let f_db_kapat = obj.declare_func_in_func(rt.db_kapat, b.func);
    let f_gui_baslat = obj.declare_func_in_func(rt.gui_baslat, b.func);
    let f_gui_pencere = obj.declare_func_in_func(rt.gui_pencere, b.func);
    let f_gui_yazi = obj.declare_func_in_func(rt.gui_yazi, b.func);
    let f_gui_dugme = obj.declare_func_in_func(rt.gui_dugme, b.func);
    let f_gui_metin_alani = obj.declare_func_in_func(rt.gui_metin_alani, b.func);
    let f_gui_metin_oku = obj.declare_func_in_func(rt.gui_metin_oku, b.func);
    let f_gui_onay = obj.declare_func_in_func(rt.gui_onay, b.func);
    let f_gui_mesaj = obj.declare_func_in_func(rt.gui_mesaj, b.func);
    let f_gui_yasam = obj.declare_func_in_func(rt.gui_yasam, b.func);
    let f_gui_goster = obj.declare_func_in_func(rt.gui_goster, b.func);
    let f_oyun_yeni = obj.declare_func_in_func(rt.oyun_yeni, b.func);
    let f_oyun_pencere = obj.declare_func_in_func(rt.oyun_pencere, b.func);
    let f_oyun_kare = obj.declare_func_in_func(rt.oyun_kare, b.func);
    let f_oyun_varlik = obj.declare_func_in_func(rt.oyun_varlik, b.func);
    let f_oyun_tasi = obj.declare_func_in_func(rt.oyun_tasi, b.func);
    let f_oyun_ciz = obj.declare_func_in_func(rt.oyun_ciz, b.func);
    let f_oyun_temizle = obj.declare_func_in_func(rt.oyun_temizle, b.func);
    let f_oyun_metin = obj.declare_func_in_func(rt.oyun_metin, b.func);
    let f_oyun_tus = obj.declare_func_in_func(rt.oyun_tus, b.func);
    let f_oyun_carpis = obj.declare_func_in_func(rt.oyun_carpis, b.func);
    let f_oyun_sure = obj.declare_func_in_func(rt.oyun_sure, b.func);
    let f_oyun_ses = obj.declare_func_in_func(rt.oyun_ses, b.func);
    let f_oyun_baslat = obj.declare_func_in_func(rt.oyun_baslat, b.func);
    let f_oyun_durdur = obj.declare_func_in_func(rt.oyun_durdur, b.func);
    let f_kayit_yeni = obj.declare_func_in_func(rt.kayit_yeni, b.func);
    let f_kayit_alan_al = obj.declare_func_in_func(rt.kayit_alan_al, b.func);
    let f_kayit_alan_yaz = obj.declare_func_in_func(rt.kayit_alan_yaz, b.func);
    let f_kayit_benzersiz = obj.declare_func_in_func(rt.kayit_benzersiz, b.func);
    let f_kayit_alt_ac = obj.declare_func_in_func(rt.kayit_alt_ac, b.func);
    let f_durum_yeni = obj.declare_func_in_func(rt.durum_yeni, b.func);
    let f_durum_alan_al = obj.declare_func_in_func(rt.durum_alan_al, b.func);
    let f_durum_alan_yaz = obj.declare_func_in_func(rt.durum_alan_yaz, b.func);
    let f_yaz_durum = obj.declare_func_in_func(rt.yaz_durum, b.func);
    let f_yaz_parca_durum = obj.declare_func_in_func(rt.yaz_parca_durum, b.func);
    let f_kapama_yeni = obj.declare_func_in_func(rt.kapama_yeni, b.func);
    let f_users: Vec<cranelift_codegen::ir::FuncRef> = user_funcs
        .iter()
        .map(|(fid, _)| obj.declare_func_in_func(*fid, b.func))
        .collect();

    let list_slot =
        b.create_sized_stack_slot(StackSlotData::new(StackSlotKind::ExplicitSlot, 8, 3));

    let mut vars = Vec::with_capacity(func.locals.len());
    for t in &func.locals {
        let var = b.declare_var(cl_ty(*t, ptr));
        vars.push(var);
    }

    let blocks: Vec<ClBlock> = func.blocks.iter().map(|_| b.create_block()).collect();
    let mut regs: Vec<Option<Value>> = vec![None; func.regs.len()];
    let mut entry_params: Vec<Value> = Vec::new();

    let trap_call = |b: &mut FunctionBuilder, kod: i32, line: u32, ok_blk: ClBlock| {
        let k = b.ins().iconst(types::I32, kod as i64);
        let l = b.ins().iconst(types::I32, line as i64);
        b.ins().call(f_hata, &[k, l]);
        b.ins().jump(ok_blk, &[]);
    };

    for bi in kadir_ir::rpo_order(func) {
        let blk = &func.blocks[bi];
        b.switch_to_block(blocks[bi]);
        if bi == 0 {
            if !func.params.is_empty() {
                b.append_block_params_for_function_params(blocks[0]);
                let pvals: Vec<Value> = b.block_params(blocks[0]).to_vec();
                entry_params = pvals.clone();
                if func.params.first() == Some(&Ty::EnvPtr) {
                    for (i, pv) in pvals.into_iter().skip(1).enumerate() {
                        b.def_var(vars[i], pv);
                    }
                } else {
                    for (i, pv) in pvals.into_iter().enumerate() {
                        b.def_var(vars[i], pv);
                    }
                }
            }
            let user_param_count = func
                .params
                .len()
                .saturating_sub(usize::from(func.params.first() == Some(&Ty::EnvPtr)));
            for (li, t) in func.locals.iter().enumerate().skip(user_param_count) {
                if t.is_heap() {
                    let z = b.ins().iconst(ptr, 0);
                    b.def_var(vars[li], z);
                }
            }
        }
        for inst in &blk.insts {
            match inst {
                Inst::ConstI { dst, v } => {
                    regs[dst.0 as usize] = Some(b.ins().iconst(types::I64, *v));
                }
                Inst::ConstF { dst, v } => {
                    regs[dst.0 as usize] = Some(b.ins().f64const(*v));
                }
                Inst::ConstB { dst, v } => {
                    regs[dst.0 as usize] = Some(b.ins().iconst(types::I8, i64::from(*v)));
                }
                Inst::ConstStr { dst, id } => {
                    let gv = obj.declare_data_in_func(str_datas[id.0 as usize], b.func);
                    regs[dst.0 as usize] = Some(b.ins().symbol_value(ptr, gv));
                }
                Inst::Load { dst, local } => {
                    regs[dst.0 as usize] = Some(b.use_var(vars[local.0 as usize]));
                }
                Inst::Store { local, src } => {
                    let val = regs[src.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.def_var(vars[local.0 as usize], val);
                }
                Inst::IToF { dst, a } => {
                    let va = regs[a.0 as usize].ok_or("tanımsız yazmaç")?;
                    regs[dst.0 as usize] = Some(b.ins().fcvt_from_sint(types::F64, va));
                }
                Inst::FNeg { dst, a } => {
                    let va = regs[a.0 as usize].ok_or("tanımsız yazmaç")?;
                    regs[dst.0 as usize] = Some(b.ins().fneg(va));
                }
                Inst::INeg { dst, a, line } => {
                    let va = regs[a.0 as usize].ok_or("tanımsız yazmaç")?;
                    let zero = b.ins().iconst(types::I64, 0);
                    let (res, ovf) = b.ins().ssub_overflow(zero, va);
                    let err_blk = b.create_block();
                    let ok_blk = b.create_block();
                    b.ins().brif(ovf, err_blk, &[], ok_blk, &[]);
                    b.switch_to_block(err_blk);
                    trap_call(&mut b, KOD_TASMA, *line, ok_blk);
                    b.switch_to_block(ok_blk);
                    regs[dst.0 as usize] = Some(res);
                }
                Inst::Not { dst, a } => {
                    let va = regs[a.0 as usize].ok_or("tanımsız yazmaç")?;
                    let one = b.ins().iconst(types::I8, 1);
                    regs[dst.0 as usize] = Some(b.ins().bxor(va, one));
                }
                Inst::Cmp {
                    dst,
                    op,
                    ty,
                    a,
                    b: rb,
                } => {
                    let va = regs[a.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vb = regs[rb.0 as usize].ok_or("tanımsız yazmaç")?;
                    let res = match ty {
                        Ty::I64 | Ty::Bool => {
                            let cc = match op {
                                CmpKind::Eq => IntCC::Equal,
                                CmpKind::Ne => IntCC::NotEqual,
                                CmpKind::Lt => IntCC::SignedLessThan,
                                CmpKind::Le => IntCC::SignedLessThanOrEqual,
                                CmpKind::Gt => IntCC::SignedGreaterThan,
                                CmpKind::Ge => IntCC::SignedGreaterThanOrEqual,
                            };
                            b.ins().icmp(cc, va, vb)
                        }
                        Ty::F64 => {
                            let cc = match op {
                                CmpKind::Eq => FloatCC::Equal,
                                CmpKind::Ne => FloatCC::NotEqual,
                                CmpKind::Lt => FloatCC::LessThan,
                                CmpKind::Le => FloatCC::LessThanOrEqual,
                                CmpKind::Gt => FloatCC::GreaterThan,
                                CmpKind::Ge => FloatCC::GreaterThanOrEqual,
                            };
                            b.ins().fcmp(cc, va, vb)
                        }
                        Ty::Str
                        | Ty::List { .. }
                        | Ty::Dict { .. }
                        | Ty::Json
                        | Ty::HttpResp
                        | Ty::Record(_)
                        | Ty::Enum(_)
                        | Ty::Func
                        | Ty::EnvPtr => {
                            let call = b.ins().call(f_esit, &[va, vb]);
                            let eq = b.inst_results(call)[0];
                            if matches!(op, CmpKind::Ne) {
                                let one = b.ins().iconst(types::I8, 1);
                                b.ins().bxor(eq, one)
                            } else {
                                eq
                            }
                        }
                    };
                    regs[dst.0 as usize] = Some(res);
                }
                Inst::Bin {
                    dst,
                    op,
                    a,
                    b: rb,
                    line,
                } => {
                    let va = regs[a.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vb = regs[rb.0 as usize].ok_or("tanımsız yazmaç")?;
                    let res = match op {
                        BinKind::IAdd | BinKind::ISub | BinKind::IMul => {
                            let (val, ovf) = match op {
                                BinKind::IAdd => b.ins().sadd_overflow(va, vb),
                                BinKind::ISub => b.ins().ssub_overflow(va, vb),
                                _ => b.ins().smul_overflow(va, vb),
                            };
                            let err_blk = b.create_block();
                            let ok_blk = b.create_block();
                            b.ins().brif(ovf, err_blk, &[], ok_blk, &[]);
                            b.switch_to_block(err_blk);
                            trap_call(&mut b, KOD_TASMA, *line, ok_blk);
                            b.switch_to_block(ok_blk);
                            val
                        }
                        BinKind::IFloorDiv | BinKind::IRem => {
                            let zero = b.ins().iconst(types::I64, 0);
                            let is_zero = b.ins().icmp(IntCC::Equal, vb, zero);
                            let err_div0 = b.create_block();
                            let chk_min = b.create_block();
                            let done_div = b.create_block();
                            let out_param = b.append_block_param(done_div, types::I64);
                            b.ins().brif(is_zero, err_div0, &[], chk_min, &[]);
                            b.switch_to_block(err_div0);
                            let k0 = b.ins().iconst(types::I32, KOD_SIFIRA_BOLME as i64);
                            let l0 = b.ins().iconst(types::I32, *line as i64);
                            b.ins().call(f_hata, &[k0, l0]);
                            b.ins().jump(done_div, &[BlockArg::Value(zero)]);

                            b.switch_to_block(chk_min);
                            let min_val = b.ins().iconst(types::I64, i64::MIN);
                            let neg_one = b.ins().iconst(types::I64, -1);
                            let is_min = b.ins().icmp(IntCC::Equal, va, min_val);
                            let is_neg1 = b.ins().icmp(IntCC::Equal, vb, neg_one);
                            let is_ovf = b.ins().band(is_min, is_neg1);
                            let err_ovf = b.create_block();
                            let do_div = b.create_block();
                            b.ins().brif(is_ovf, err_ovf, &[], do_div, &[]);
                            b.switch_to_block(err_ovf);
                            let k1 = b.ins().iconst(types::I32, KOD_TASMA as i64);
                            let l1 = b.ins().iconst(types::I32, *line as i64);
                            b.ins().call(f_hata, &[k1, l1]);
                            b.ins().jump(done_div, &[BlockArg::Value(zero)]);

                            b.switch_to_block(do_div);
                            let q = b.ins().sdiv(va, vb);
                            let r = b.ins().srem(va, vb);
                            let xor = b.ins().bxor(va, vb);
                            let diff_sign = b.ins().icmp(IntCC::SignedLessThan, xor, zero);
                            let rem_nz = b.ins().icmp(IntCC::NotEqual, r, zero);
                            let adj = b.ins().band(diff_sign, rem_nz);
                            let one = b.ins().iconst(types::I64, 1);
                            let q_adj = b.ins().isub(q, one);
                            let r_adj = b.ins().iadd(r, vb);
                            let res_v = if matches!(op, BinKind::IFloorDiv) {
                                b.ins().select(adj, q_adj, q)
                            } else {
                                b.ins().select(adj, r_adj, r)
                            };
                            b.ins().jump(done_div, &[BlockArg::Value(res_v)]);
                            b.switch_to_block(done_div);
                            out_param
                        }
                        BinKind::FAdd => b.ins().fadd(va, vb),
                        BinKind::FSub => b.ins().fsub(va, vb),
                        BinKind::FMul => b.ins().fmul(va, vb),
                        BinKind::FDiv => {
                            let zero = b.ins().f64const(0.0);
                            let is_zero = b.ins().fcmp(FloatCC::Equal, vb, zero);
                            let err_blk = b.create_block();
                            let ok_blk = b.create_block();
                            b.ins().brif(is_zero, err_blk, &[], ok_blk, &[]);
                            b.switch_to_block(err_blk);
                            trap_call(&mut b, KOD_SIFIRA_BOLME, *line, ok_blk);
                            b.switch_to_block(ok_blk);
                            b.ins().fdiv(va, vb)
                        }
                    };
                    regs[dst.0 as usize] = Some(res);
                }
                Inst::CheckNonNeg { a, line } => {
                    let va = regs[a.0 as usize].ok_or("tanımsız yazmaç")?;
                    let zero = b.ins().iconst(types::I64, 0);
                    let is_neg = b.ins().icmp(IntCC::SignedLessThan, va, zero);
                    let err_blk = b.create_block();
                    let ok_blk = b.create_block();
                    b.ins().brif(is_neg, err_blk, &[], ok_blk, &[]);
                    b.switch_to_block(err_blk);
                    trap_call(&mut b, KOD_NEGATIF_TEKRAR, *line, ok_blk);
                    b.switch_to_block(ok_blk);
                }
                Inst::Print { ty, src } => {
                    let val = regs[src.0 as usize].ok_or("tanımsız yazmaç")?;
                    match ty {
                        Ty::I64 => {
                            b.ins().call(f_yaz_tam, &[val]);
                        }
                        Ty::F64 => {
                            b.ins().call(f_yaz_ondalik, &[val]);
                        }
                        Ty::Bool => {
                            b.ins().call(f_yaz_mantik, &[val]);
                        }
                        Ty::Str => {
                            b.ins().call(f_yaz_metin, &[val]);
                        }
                        Ty::List { elem_print, .. } => {
                            let ep = b.ins().iconst(types::I8, *elem_print as i64);
                            b.ins().call(f_yaz_liste, &[val, ep]);
                        }
                        Ty::Dict { .. } => {
                            b.ins().call(f_yaz_sozluk, &[val]);
                        }
                        Ty::Json => {
                            b.ins().call(f_yaz_json, &[val]);
                        }
                        Ty::HttpResp => {
                            let s = b.ins().call(f_http_icerik, &[val]);
                            let sr = b.inst_results(s)[0];
                            b.ins().call(f_yaz_metin, &[sr]);
                            b.ins().call(f_release, &[sr]);
                        }
                        Ty::Record(_) => {
                            b.ins().call(f_yaz_json, &[val]);
                        }
                        Ty::Enum(_) => {
                            b.ins().call(f_yaz_durum, &[val]);
                        }
                        Ty::Func | Ty::EnvPtr => {
                            return Err("iş değeri doğrudan yazdırılamaz".into());
                        }
                    }
                }
                Inst::PrintPart { ty, src } => {
                    let val = regs[src.0 as usize].ok_or("tanımsız yazmaç")?;
                    match ty {
                        Ty::I64 => {
                            b.ins().call(f_yaz_parca_tam, &[val]);
                        }
                        Ty::F64 => {
                            b.ins().call(f_yaz_parca_ondalik, &[val]);
                        }
                        Ty::Bool => {
                            b.ins().call(f_yaz_parca_mantik, &[val]);
                        }
                        Ty::Str => {
                            b.ins().call(f_yaz_parca_metin, &[val]);
                        }
                        Ty::List { elem_print, .. } => {
                            let ep = b.ins().iconst(types::I8, *elem_print as i64);
                            b.ins().call(f_yaz_parca_liste, &[val, ep]);
                        }
                        Ty::Dict { .. } => {
                            b.ins().call(f_yaz_parca_sozluk, &[val]);
                        }
                        Ty::Json => {
                            b.ins().call(f_yaz_parca_json, &[val]);
                        }
                        Ty::HttpResp => {
                            let s = b.ins().call(f_http_icerik, &[val]);
                            let sr = b.inst_results(s)[0];
                            b.ins().call(f_yaz_parca_metin, &[sr]);
                            b.ins().call(f_release, &[sr]);
                        }
                        Ty::Record(_) => {
                            b.ins().call(f_yaz_parca_json, &[val]);
                        }
                        Ty::Enum(_) => {
                            b.ins().call(f_yaz_parca_durum, &[val]);
                        }
                        Ty::Func | Ty::EnvPtr => {
                            return Err("iş değeri metin içinde doğrudan yazdırılamaz".into());
                        }
                    }
                }
                Inst::PrintNewline => {
                    b.ins().call(f_yaz_satir_sonu, &[]);
                }
                Inst::Retain { ptr: p } => {
                    let v = regs[p.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_retain, &[v]);
                }
                Inst::ReleaseVal { ptr: p } => {
                    let v = regs[p.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_release, &[v]);
                }
                Inst::ReleaseLocal { local } => {
                    let v = b.use_var(vars[local.0 as usize]);
                    b.ins().call(f_release, &[v]);
                    let z = b.ins().iconst(ptr, 0);
                    b.def_var(vars[local.0 as usize], z);
                }
                Inst::ListNew {
                    dst,
                    elem_kind,
                    elem_print,
                } => {
                    let ek = b.ins().iconst(types::I8, *elem_kind as i64);
                    let ep = b.ins().iconst(types::I8, *elem_print as i64);
                    let call = b.ins().call(f_liste_yeni, &[ek, ep]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::ListLen { dst, list } => {
                    let lv = regs[list.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_liste_uzunluk, &[lv]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::ListGet {
                    dst,
                    list,
                    elem_ty,
                    idx1,
                    line,
                } => {
                    let lv = regs[list.0 as usize].ok_or("tanımsız yazmaç")?;
                    let iv = regs[idx1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let ln = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_liste_al, &[lv, iv, ln]);
                    let raw = b.inst_results(call)[0];
                    regs[dst.0 as usize] = Some(from_u64(&mut b, raw, *elem_ty));
                }
                Inst::ListContains {
                    dst,
                    list,
                    item,
                    item_ty,
                } => {
                    let lv = regs[list.0 as usize].ok_or("tanımsız yazmaç")?;
                    let iv = regs[item.0 as usize].ok_or("tanımsız yazmaç")?;
                    let u = to_u64(&mut b, iv, *item_ty);
                    let call = b.ins().call(f_liste_var_mi, &[lv, u]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::ListPush {
                    list_local,
                    item,
                    item_ty,
                } => {
                    let iv = regs[item.0 as usize].ok_or("tanımsız yazmaç")?;
                    let u = to_u64(&mut b, iv, *item_ty);
                    let cur = b.use_var(vars[list_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    b.ins().call(f_liste_ekle, &[addr, u]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[list_local.0 as usize], updated);
                }
                Inst::ListSetAt {
                    list_local,
                    idx1,
                    item,
                    item_ty,
                    line,
                } => {
                    let ix = regs[idx1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let iv = regs[item.0 as usize].ok_or("tanımsız yazmaç")?;
                    let u = to_u64(&mut b, iv, *item_ty);
                    let ln = b.ins().iconst(types::I32, *line as i64);
                    let cur = b.use_var(vars[list_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    b.ins().call(f_liste_ayarla, &[addr, ix, u, ln]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[list_local.0 as usize], updated);
                }
                Inst::ListRemoveAt {
                    list_local,
                    idx1,
                    line,
                } => {
                    let ix = regs[idx1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let ln = b.ins().iconst(types::I32, *line as i64);
                    let cur = b.use_var(vars[list_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    b.ins().call(f_liste_cikar_sira, &[addr, ix, ln]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[list_local.0 as usize], updated);
                }
                Inst::ListRemoveVal {
                    list_local,
                    item,
                    item_ty,
                    line,
                } => {
                    let iv = regs[item.0 as usize].ok_or("tanımsız yazmaç")?;
                    let u = to_u64(&mut b, iv, *item_ty);
                    let ln = b.ins().iconst(types::I32, *line as i64);
                    let cur = b.use_var(vars[list_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    b.ins().call(f_liste_cikar_deger, &[addr, u, ln]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[list_local.0 as usize], updated);
                }
                Inst::ListSort {
                    list_local,
                    elem_sort,
                    descending,
                } => {
                    let es = b.ins().iconst(types::I8, *elem_sort as i64);
                    let az = b.ins().iconst(types::I8, i64::from(*descending));
                    let cur = b.use_var(vars[list_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    b.ins().call(f_liste_sirala, &[addr, es, az]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[list_local.0 as usize], updated);
                }
                Inst::ListClear { list_local } => {
                    let cur = b.use_var(vars[list_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    b.ins().call(f_liste_bosalt, &[addr]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[list_local.0 as usize], updated);
                }
                Inst::DictNew {
                    dst,
                    key_kind,
                    val_kind,
                    key_print,
                    val_print,
                } => {
                    let kk = b.ins().iconst(types::I8, *key_kind as i64);
                    let vk = b.ins().iconst(types::I8, *val_kind as i64);
                    let kp = b.ins().iconst(types::I8, *key_print as i64);
                    let vp = b.ins().iconst(types::I8, *val_print as i64);
                    let call = b.ins().call(f_sozluk_yeni, &[kk, vk, kp, vp]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::DictLen { dst, dict } => {
                    let dv = regs[dict.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_sozluk_uzunluk, &[dv]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::DictGet {
                    dst,
                    dict,
                    val_ty,
                    key,
                    key_ty,
                    line,
                } => {
                    let dv = regs[dict.0 as usize].ok_or("tanımsız yazmaç")?;
                    let kv = regs[key.0 as usize].ok_or("tanımsız yazmaç")?;
                    let ku = to_u64(&mut b, kv, *key_ty);
                    let ln = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_sozluk_al, &[dv, ku, ln]);
                    let raw = b.inst_results(call)[0];
                    regs[dst.0 as usize] = Some(from_u64(&mut b, raw, *val_ty));
                }
                Inst::DictSet {
                    dict_local,
                    key,
                    key_ty,
                    val,
                    val_ty,
                } => {
                    let kv = regs[key.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vv = regs[val.0 as usize].ok_or("tanımsız yazmaç")?;
                    let ku = to_u64(&mut b, kv, *key_ty);
                    let vu = to_u64(&mut b, vv, *val_ty);
                    let cur = b.use_var(vars[dict_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    b.ins().call(f_sozluk_ayarla, &[addr, ku, vu]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[dict_local.0 as usize], updated);
                }
                Inst::DictRemove {
                    dict_local,
                    key,
                    key_ty,
                    line,
                } => {
                    let kv = regs[key.0 as usize].ok_or("tanımsız yazmaç")?;
                    let ku = to_u64(&mut b, kv, *key_ty);
                    let ln = b.ins().iconst(types::I32, *line as i64);
                    let cur = b.use_var(vars[dict_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    b.ins().call(f_sozluk_cikar, &[addr, ku, ln]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[dict_local.0 as usize], updated);
                }
                Inst::DictContains {
                    dst,
                    dict,
                    key,
                    key_ty,
                } => {
                    let dv = regs[dict.0 as usize].ok_or("tanımsız yazmaç")?;
                    let kv = regs[key.0 as usize].ok_or("tanımsız yazmaç")?;
                    let ku = to_u64(&mut b, kv, *key_ty);
                    let call = b.ins().call(f_sozluk_var_mi, &[dv, ku]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::DictKeyAt {
                    dst,
                    dict,
                    key_ty,
                    idx1,
                    line,
                } => {
                    let dv = regs[dict.0 as usize].ok_or("tanımsız yazmaç")?;
                    let iv = regs[idx1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let ln = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_sozluk_anahtar_al, &[dv, iv, ln]);
                    let raw = b.inst_results(call)[0];
                    regs[dst.0 as usize] = Some(from_u64(&mut b, raw, *key_ty));
                }
                Inst::DictValAt {
                    dst,
                    dict,
                    val_ty,
                    idx1,
                    line,
                } => {
                    let dv = regs[dict.0 as usize].ok_or("tanımsız yazmaç")?;
                    let iv = regs[idx1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let ln = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_sozluk_deger_al, &[dv, iv, ln]);
                    let raw = b.inst_results(call)[0];
                    regs[dst.0 as usize] = Some(from_u64(&mut b, raw, *val_ty));
                }
                Inst::Ask {
                    dst,
                    ty,
                    prompt,
                    var_name,
                    line,
                } => {
                    let pv = regs[prompt.0 as usize].ok_or("tanımsız yazmaç")?;
                    let ln = b.ins().iconst(types::I32, *line as i64);
                    let call = match ty {
                        Ty::Str => b.ins().call(f_sor_metin, &[pv, ln]),
                        Ty::I64 | Ty::F64 | Ty::Bool => {
                            let gv =
                                obj.declare_data_in_func(str_datas[var_name.0 as usize], b.func);
                            let vn = b.ins().symbol_value(ptr, gv);
                            let f = match ty {
                                Ty::I64 => f_sor_tam,
                                Ty::F64 => f_sor_ondalik,
                                _ => f_sor_mantik,
                            };
                            b.ins().call(f, &[pv, vn, ln])
                        }
                        _ => return Err("bu tür girdi okunamaz".into()),
                    };
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::Call {
                    dst,
                    func_idx,
                    args,
                } => {
                    let mut arg_vals = Vec::with_capacity(args.len());
                    for (r, _) in args {
                        arg_vals.push(regs[r.0 as usize].ok_or("tanımsız yazmaç")?);
                    }
                    let call = b.ins().call(f_users[*func_idx as usize], &arg_vals);
                    if let Some(d) = dst {
                        regs[d.0 as usize] = Some(b.inst_results(call)[0]);
                    }
                }
                Inst::CheckErr { dst } => {
                    let call = b.ins().call(f_hata_var_mi, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TakeErr { dst } => {
                    let call = b.ins().call(f_hata_al, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::PrintErrAndExit => {
                    b.ins().call(f_hata_yaz_cik, &[]);
                }
                Inst::DepthInc { line } => {
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_derinlik_artir, &[l]);
                }
                Inst::DepthDec => {
                    b.ins().call(f_derinlik_azalt, &[]);
                }
                Inst::FileRead { dst, path, line } => {
                    let p = regs[path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_dosya_oku, &[p, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::FileWrite {
                    content,
                    path,
                    append,
                    line,
                } => {
                    let c = regs[content.0 as usize].ok_or("tanımsız yazmaç")?;
                    let p = regs[path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let f = if *append { f_dosya_ekle } else { f_dosya_yaz };
                    b.ins().call(f, &[c, p, l]);
                }
                Inst::PathDelete { path, is_dir, line } => {
                    let p = regs[path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let f = if *is_dir { f_klasor_sil } else { f_dosya_sil };
                    b.ins().call(f, &[p, l]);
                }
                Inst::FileCopy {
                    src,
                    dst_path,
                    line,
                } => {
                    let s = regs[src.0 as usize].ok_or("tanımsız yazmaç")?;
                    let d = regs[dst_path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_dosya_kopyala, &[s, d, l]);
                }
                Inst::FileRename {
                    old_path,
                    new_path,
                    line,
                } => {
                    let o = regs[old_path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let n = regs[new_path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_dosya_adlandir, &[o, n, l]);
                }
                Inst::DirCreate { path, line } => {
                    let p = regs[path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_klasor_olustur, &[p, l]);
                }
                Inst::DirList { dst, path, line } => {
                    let p = regs[path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_klasor_listele, &[p, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextLen { dst, text } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_uzunluk, &[t]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextIndex {
                    dst,
                    text,
                    idx1,
                    line,
                } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let i = regs[idx1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_metin_karakter, &[t, i, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextSlice {
                    dst,
                    text,
                    bas1,
                    bit1,
                    line,
                } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let b1 = regs[bas1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let b2 = regs[bit1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_metin_parca, &[t, b1, b2, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextUpper { dst, text } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_buyut, &[t]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextLower { dst, text } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_kucult, &[t]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextTrim { dst, text } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_kirp, &[t]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextConcat { dst, a, b: rhs } => {
                    let va = regs[a.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vb = regs[rhs.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_birlestir, &[va, vb]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextContains { dst, text, needle } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let n = regs[needle.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_iceriyor_mu, &[t, n]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextStartsWith { dst, text, prefix } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let p = regs[prefix.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_basliyor_mu, &[t, p]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextEndsWith { dst, text, suffix } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let s = regs[suffix.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_bitiyor_mu, &[t, s]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextReplace {
                    dst,
                    text,
                    old,
                    new,
                } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let o = regs[old.0 as usize].ok_or("tanımsız yazmaç")?;
                    let n = regs[new.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_degistir, &[t, o, n]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TextSplit { dst, text, sep } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let s = regs[sep.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_metin_bol, &[t, s]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::NowDate { dst } => {
                    let call = b.ins().call(f_su_anki_tarih, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::NowTime { dst } => {
                    let call = b.ins().call(f_su_anki_saat, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TimeZone { dst } => {
                    let call = b.ins().call(f_zaman_dilimi, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::MonotonicMs { dst } => {
                    let call = b.ins().call(f_sure_ms, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::DateAddDays {
                    dst,
                    date,
                    days,
                    line,
                } => {
                    let dt = regs[date.0 as usize].ok_or("tanımsız yazmaç")?;
                    let dy = regs[days.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_tarihe_gun_ekle, &[dt, dy, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::TimeAddHours {
                    dst,
                    time,
                    hours,
                    line,
                } => {
                    let tm = regs[time.0 as usize].ok_or("tanımsız yazmaç")?;
                    let hr = regs[hours.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_saate_saat_ekle, &[tm, hr, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::DateDiffDays { dst, t1, t2, line } => {
                    let r1 = regs[t1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let r2 = regs[t2.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_tarih_farki_gun, &[r1, r2, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::JsonParse { dst, text, line } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_json_coz, &[t, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::JsonEmptyObj { dst } => {
                    let call = b.ins().call(f_json_bos_nesne, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::JsonEmptyArr { dst } => {
                    let call = b.ins().call(f_json_bos_dizi, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::JsonValid { dst, text } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_json_gecerli_mi, &[t]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::JsonStringify { dst, json } => {
                    let j = regs[json.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_json_metne, &[j]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::JsonField {
                    dst,
                    json,
                    key,
                    line,
                } => {
                    let j = regs[json.0 as usize].ok_or("tanımsız yazmaç")?;
                    let k = regs[key.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_json_alan_al, &[j, k, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::JsonArrayAt {
                    dst,
                    json,
                    idx1,
                    line,
                } => {
                    let j = regs[json.0 as usize].ok_or("tanımsız yazmaç")?;
                    let i = regs[idx1.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_json_dizi_al, &[j, i, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::JsonSetField {
                    json_local,
                    key,
                    val,
                    val_ty,
                    line,
                } => {
                    let cur = b.use_var(vars[json_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    let k = regs[key.0 as usize].ok_or("tanımsız yazmaç")?;
                    let v_raw = regs[val.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vb = to_u64(&mut b, v_raw, *val_ty);
                    let tur = match val_ty {
                        Ty::I64 => 0,
                        Ty::F64 => 1,
                        Ty::Bool => 2,
                        Ty::Str => 3,
                        Ty::Json => 4,
                        _ => 5,
                    };
                    let tur_v = b.ins().iconst(types::I8, tur);
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_json_alan_ayarla, &[addr, k, vb, tur_v, l]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[json_local.0 as usize], updated);
                }
                Inst::JsonPush {
                    json_local,
                    val,
                    val_ty,
                    line,
                } => {
                    let cur = b.use_var(vars[json_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    let v_raw = regs[val.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vb = to_u64(&mut b, v_raw, *val_ty);
                    let tur = match val_ty {
                        Ty::I64 => 0,
                        Ty::F64 => 1,
                        Ty::Bool => 2,
                        Ty::Str => 3,
                        Ty::Json => 4,
                        _ => 5,
                    };
                    let tur_v = b.ins().iconst(types::I8, tur);
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_json_dizi_ekle, &[addr, vb, tur_v, l]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[json_local.0 as usize], updated);
                }
                Inst::JsonRemove {
                    json_local,
                    key,
                    line,
                } => {
                    let cur = b.use_var(vars[json_local.0 as usize]);
                    let addr = b.ins().stack_addr(ptr, list_slot, 0);
                    b.ins().store(MemFlagsData::new(), cur, addr, 0);
                    let k = regs[key.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_json_alan_cikar, &[addr, k, l]);
                    let updated = b.ins().load(ptr, MemFlagsData::new(), addr, 0);
                    b.def_var(vars[json_local.0 as usize], updated);
                }
                Inst::JsonLen { dst, json } => {
                    let j = regs[json.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_json_uzunluk, &[j]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::JsonContains { dst, json, key } => {
                    let j = regs[json.0 as usize].ok_or("tanımsız yazmaç")?;
                    let k = regs[key.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_json_var_mi, &[j, k]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::HttpRequest {
                    dst,
                    method,
                    url,
                    body,
                    ct,
                    line,
                } => {
                    let m = regs[method.0 as usize].ok_or("tanımsız yazmaç")?;
                    let u = regs[url.0 as usize].ok_or("tanımsız yazmaç")?;
                    let bv = match body {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(ptr, 0),
                    };
                    let cv = match ct {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(ptr, 0),
                    };
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_http_istek, &[m, u, bv, cv, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::HttpRespStatus { dst, resp } => {
                    let r = regs[resp.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_http_durum, &[r]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::HttpRespBody { dst, resp } => {
                    let r = regs[resp.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_http_icerik, &[r]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::HttpServerNew { dst } => {
                    let call = b.ins().call(f_sunucu_yeni, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::HttpRoute {
                    server,
                    method,
                    path,
                    handler_func_idx,
                } => {
                    let s = regs[server.0 as usize].ok_or("tanımsız yazmaç")?;
                    let m = regs[method.0 as usize].ok_or("tanımsız yazmaç")?;
                    let p = regs[path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let fref = f_users[*handler_func_idx as usize];
                    let faddr = b.ins().func_addr(ptr, fref);
                    b.ins().call(f_sunucu_rota_ekle, &[s, m, p, faddr]);
                }
                Inst::HttpReqBody { dst, istek } => {
                    let i = regs[istek.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_istek_govde, &[i]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::HttpReqPath { dst, istek } => {
                    let i = regs[istek.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_istek_yol, &[i]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::HttpReply {
                    istek,
                    status,
                    body,
                    ct,
                } => {
                    let i = regs[istek.0 as usize].ok_or("tanımsız yazmaç")?;
                    let st = regs[status.0 as usize].ok_or("tanımsız yazmaç")?;
                    let bd = regs[body.0 as usize].ok_or("tanımsız yazmaç")?;
                    let cv = regs[ct.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_istek_yanit_gonder, &[i, st, bd, cv]);
                }
                Inst::HttpServeBg {
                    dst_port,
                    server,
                    port,
                    line,
                } => {
                    let s = regs[server.0 as usize].ok_or("tanımsız yazmaç")?;
                    let p = regs[port.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_sunucu_baslat_ap, &[s, p, l]);
                    regs[dst_port.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::HttpServeWait { server, port, line } => {
                    let s = regs[server.0 as usize].ok_or("tanımsız yazmaç")?;
                    let p = regs[port.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_sunucu_baslat_bekle, &[s, p, l]);
                }
                Inst::HttpServerStop { server } => {
                    let s = regs[server.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_sunucu_durdur, &[s]);
                }
                Inst::WsConnect { dst, url, line } => {
                    let u = regs[url.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_ws_baglan, &[u, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::WsSend { conn, msg, line } => {
                    let c = regs[conn.0 as usize].ok_or("tanımsız yazmaç")?;
                    let m = regs[msg.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_ws_gonder, &[c, m, l]);
                }
                Inst::WsRecv { dst, conn, line } => {
                    let c = regs[conn.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_ws_al, &[c, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::WsClose { conn } => {
                    let c = regs[conn.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_ws_kapat, &[c]);
                }
                Inst::DbConnect { dst, path, line } => {
                    let p = regs[path.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_db_baglan, &[p, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::DbExec {
                    db,
                    sql,
                    params,
                    line,
                } => {
                    let d = regs[db.0 as usize].ok_or("tanımsız yazmaç")?;
                    let s = regs[sql.0 as usize].ok_or("tanımsız yazmaç")?;
                    let pv = match params {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(ptr, 0),
                    };
                    let l = b.ins().iconst(types::I32, *line as i64);
                    b.ins().call(f_db_calistir, &[d, s, pv, l]);
                }
                Inst::DbQuery {
                    dst,
                    db,
                    sql,
                    params,
                    line,
                } => {
                    let d = regs[db.0 as usize].ok_or("tanımsız yazmaç")?;
                    let s = regs[sql.0 as usize].ok_or("tanımsız yazmaç")?;
                    let pv = match params {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(ptr, 0),
                    };
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let call = b.ins().call(f_db_sorgula, &[d, s, pv, l]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::DbTx { db, op, line } => {
                    let d = regs[db.0 as usize].ok_or("tanımsız yazmaç")?;
                    let l = b.ins().iconst(types::I32, *line as i64);
                    let f = match op {
                        0 => f_db_islem_baslat,
                        1 => f_db_islem_onayla,
                        _ => f_db_islem_geri_al,
                    };
                    b.ins().call(f, &[d, l]);
                }
                Inst::DbClose { db } => {
                    let d = regs[db.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_db_kapat, &[d]);
                }
                Inst::GuiInit { name } => {
                    let n = match name {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(ptr, 0),
                    };
                    b.ins().call(f_gui_baslat, &[n]);
                }
                Inst::GuiWindowProp {
                    title,
                    width,
                    height,
                } => {
                    let t = match title {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(ptr, 0),
                    };
                    let w = match width {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(types::I64, -1),
                    };
                    let h = match height {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(types::I64, -1),
                    };
                    b.ins().call(f_gui_pencere, &[t, w, h]);
                }
                Inst::GuiAddLabel { text } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_gui_yazi, &[t]);
                }
                Inst::GuiAddButton { text } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let null_fn = b.ins().iconst(ptr, 0);
                    b.ins().call(f_gui_dugme, &[t, null_fn]);
                }
                Inst::GuiAddTextInput { name, hint } => {
                    let n = regs[name.0 as usize].ok_or("tanımsız yazmaç")?;
                    let h = match hint {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(ptr, 0),
                    };
                    b.ins().call(f_gui_metin_alani, &[n, h]);
                }
                Inst::GuiAddCheckbox { text } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_gui_onay, &[t]);
                }
                Inst::GuiOnClick {
                    button,
                    handler_func_idx,
                } => {
                    let bt = regs[button.0 as usize].ok_or("tanımsız yazmaç")?;
                    let fref = f_users[*handler_func_idx as usize];
                    let faddr = b.ins().func_addr(ptr, fref);
                    b.ins().call(f_gui_dugme, &[bt, faddr]);
                }
                Inst::GuiLifecycle {
                    kind,
                    handler_func_idx,
                } => {
                    let kv = b.ins().iconst(types::I8, *kind as i64);
                    let fref = f_users[*handler_func_idx as usize];
                    let faddr = b.ins().func_addr(ptr, fref);
                    b.ins().call(f_gui_yasam, &[kv, faddr]);
                }
                Inst::GuiMessage { msg } => {
                    let m = regs[msg.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_gui_mesaj, &[m]);
                }
                Inst::GuiReadInput { dst, name } => {
                    let n = regs[name.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_gui_metin_oku, &[n]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::GuiRun => {
                    b.ins().call(f_gui_goster, &[]);
                }
                Inst::GameNew => {
                    b.ins().call(f_oyun_yeni, &[]);
                }
                Inst::GameWindowProp {
                    title,
                    width,
                    height,
                } => {
                    let t = match title {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(ptr, 0),
                    };
                    let w = match width {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(types::I64, -1),
                    };
                    let h = match height {
                        Some(r) => regs[r.0 as usize].ok_or("tanımsız yazmaç")?,
                        None => b.ins().iconst(types::I64, -1),
                    };
                    b.ins().call(f_oyun_pencere, &[t, w, h]);
                }
                Inst::GameEntity {
                    name,
                    x,
                    y,
                    w,
                    h,
                    color,
                } => {
                    let n = regs[name.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vx = regs[x.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vy = regs[y.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vw = regs[w.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vh = regs[h.0 as usize].ok_or("tanımsız yazmaç")?;
                    let c = regs[color.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_oyun_varlik, &[n, vx, vy, vw, vh, c]);
                }
                Inst::GameLoop { handler_func_idx } => {
                    let fref = f_users[*handler_func_idx as usize];
                    let faddr = b.ins().func_addr(ptr, fref);
                    b.ins().call(f_oyun_kare, &[faddr]);
                }
                Inst::GameClear { color } => {
                    let c = regs[color.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_oyun_temizle, &[c]);
                }
                Inst::GameDrawEntity { name } => {
                    let n = regs[name.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_oyun_ciz, &[n]);
                }
                Inst::GameDrawText { text, x, y } => {
                    let t = regs[text.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vx = regs[x.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vy = regs[y.0 as usize].ok_or("tanımsız yazmaç")?;
                    let sz = b.ins().f64const(24.0);
                    let null_c = b.ins().iconst(ptr, 0);
                    b.ins().call(f_oyun_metin, &[t, vx, vy, sz, null_c]);
                }
                Inst::GameMoveEntity { name, dx, dy } => {
                    let n = regs[name.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vx = regs[dx.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vy = regs[dy.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_oyun_tasi, &[n, vx, vy]);
                }
                Inst::GameKeyDown { dst, key } => {
                    let k = regs[key.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_oyun_tus, &[k]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::GameCollide { dst, a, b: rhs } => {
                    let va = regs[a.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vb = regs[rhs.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_oyun_carpis, &[va, vb]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::GameDeltaTime { dst } => {
                    let call = b.ins().call(f_oyun_sure, &[]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::GamePlaySound { sound } => {
                    let s = regs[sound.0 as usize].ok_or("tanımsız yazmaç")?;
                    b.ins().call(f_oyun_ses, &[s]);
                }
                Inst::GameStart => {
                    b.ins().call(f_oyun_baslat, &[]);
                }
                Inst::GameStop => {
                    b.ins().call(f_oyun_durdur, &[]);
                }
                Inst::RecordNew {
                    dst,
                    record_id,
                    elem_kinds,
                } => {
                    let slot =
                        b.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
                            cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
                            elem_kinds.len().max(1) as u32,
                            0,
                        ));
                    let tip_ptr = b.ins().stack_addr(ptr, slot, 0);
                    for (idx, ek) in elem_kinds.iter().enumerate() {
                        let kv = b.ins().iconst(types::I8, *ek as i64);
                        b.ins().store(MemFlagsData::new(), kv, tip_ptr, idx as i32);
                    }
                    let rid = b.ins().iconst(types::I32, *record_id as i64);
                    let n = b.ins().iconst(types::I32, elem_kinds.len() as i64);
                    let call = b.ins().call(f_kayit_yeni, &[rid, n, tip_ptr]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::RecordGet {
                    dst,
                    rec,
                    field_idx,
                    field_ty,
                } => {
                    let rv = regs[rec.0 as usize].ok_or("tanımsız yazmaç")?;
                    let fi = b.ins().iconst(types::I32, *field_idx as i64);
                    let call = b.ins().call(f_kayit_alan_al, &[rv, fi]);
                    let raw = b.inst_results(call)[0];
                    regs[dst.0 as usize] = Some(from_u64(&mut b, raw, *field_ty));
                }
                Inst::RecordSetReg {
                    dst,
                    rec,
                    field_idx,
                    item,
                    item_ty,
                } => {
                    let rv = regs[rec.0 as usize].ok_or("tanımsız yazmaç")?;
                    let fi = b.ins().iconst(types::I32, *field_idx as i64);
                    let iv = regs[item.0 as usize].ok_or("tanımsız yazmaç")?;
                    let u = to_u64(&mut b, iv, *item_ty);
                    let call = b.ins().call(f_kayit_alan_yaz, &[rv, fi, u]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::RecordUnique { dst, rec, .. } => {
                    let rv = regs[rec.0 as usize].ok_or("tanımsız yazmaç")?;
                    let call = b.ins().call(f_kayit_benzersiz, &[rv]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::RecordOpenChild {
                    dst,
                    parent,
                    field_idx,
                    ..
                } => {
                    let pv = regs[parent.0 as usize].ok_or("tanımsız yazmaç")?;
                    let fi = b.ins().iconst(types::I32, *field_idx as i64);
                    let call = b.ins().call(f_kayit_alt_ac, &[pv, fi]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::EnumNew {
                    dst,
                    enum_id,
                    tag,
                    elem_kinds,
                } => {
                    let tip_ptr = if elem_kinds.is_empty() {
                        b.ins().iconst(ptr, 0)
                    } else {
                        let slot =
                            b.create_sized_stack_slot(cranelift_codegen::ir::StackSlotData::new(
                                cranelift_codegen::ir::StackSlotKind::ExplicitSlot,
                                elem_kinds.len() as u32,
                                0,
                            ));
                        let addr = b.ins().stack_addr(ptr, slot, 0);
                        for (idx, ek) in elem_kinds.iter().enumerate() {
                            let kv = b.ins().iconst(types::I8, *ek as i64);
                            b.ins().store(MemFlagsData::new(), kv, addr, idx as i32);
                        }
                        addr
                    };
                    let eid = b.ins().iconst(types::I32, *enum_id as i64);
                    let tag_v = b.ins().iconst(types::I16, *tag as i64);
                    let n = b.ins().iconst(types::I16, elem_kinds.len() as i64);
                    let call = b.ins().call(f_durum_yeni, &[eid, tag_v, n, tip_ptr]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::EnumSetReg {
                    dst,
                    enum_val,
                    field_idx,
                    item,
                    item_ty,
                } => {
                    let dv = regs[enum_val.0 as usize].ok_or("tanımsız yazmaç")?;
                    let fi = b.ins().iconst(types::I32, *field_idx as i64);
                    let iv = regs[item.0 as usize].ok_or("tanımsız yazmaç")?;
                    let u = to_u64(&mut b, iv, *item_ty);
                    let call = b.ins().call(f_durum_alan_yaz, &[dv, fi, u]);
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::EnumTag { dst, enum_val } => {
                    let dv = regs[enum_val.0 as usize].ok_or("tanımsız yazmaç")?;
                    let raw16 = b.ins().load(types::I16, MemFlagsData::new(), dv, 12);
                    let tag64 = b.ins().uextend(types::I64, raw16);
                    regs[dst.0 as usize] = Some(tag64);
                }
                Inst::EnumField {
                    dst,
                    enum_val,
                    field_idx,
                    field_ty,
                } => {
                    let dv = regs[enum_val.0 as usize].ok_or("tanımsız yazmaç")?;
                    let fi = b.ins().iconst(types::I32, *field_idx as i64);
                    let call = b.ins().call(f_durum_alan_al, &[dv, fi]);
                    let raw = b.inst_results(call)[0];
                    regs[dst.0 as usize] = Some(from_u64(&mut b, raw, *field_ty));
                }
                Inst::ParamGet { dst, idx } => {
                    let pv = *entry_params
                        .get(*idx as usize)
                        .ok_or("tanımsız giriş parametresi")?;
                    regs[dst.0 as usize] = Some(pv);
                }
                Inst::ClosureNew {
                    dst,
                    func_idx,
                    capture_kinds,
                    captures,
                } => {
                    let fref = *f_users
                        .get(*func_idx as usize)
                        .ok_or("tanımsız kapama fonksiyonu")?;
                    let fn_ptr_val = b.ins().func_addr(ptr, fref);
                    let env_len_val = b.ins().iconst(types::I32, captures.len() as i64);
                    let (kinds_ptr, vals_ptr) = if captures.is_empty() {
                        (b.ins().iconst(ptr, 0), b.ins().iconst(ptr, 0))
                    } else {
                        let kinds_slot = b.create_sized_stack_slot(StackSlotData::new(
                            StackSlotKind::ExplicitSlot,
                            capture_kinds.len() as u32,
                            0,
                        ));
                        let kaddr = b.ins().stack_addr(ptr, kinds_slot, 0);
                        for (idx, k) in capture_kinds.iter().enumerate() {
                            let kv = b.ins().iconst(types::I8, *k as i64);
                            b.ins().store(MemFlagsData::new(), kv, kaddr, idx as i32);
                        }
                        let vals_slot = b.create_sized_stack_slot(StackSlotData::new(
                            StackSlotKind::ExplicitSlot,
                            (captures.len() * 8) as u32,
                            3,
                        ));
                        let vaddr = b.ins().stack_addr(ptr, vals_slot, 0);
                        for (idx, r) in captures.iter().enumerate() {
                            let rv = regs[r.0 as usize].ok_or("tanımsız yazmaç")?;
                            let u = to_u64(&mut b, rv, func.regs[r.0 as usize]);
                            b.ins()
                                .store(MemFlagsData::new(), u, vaddr, (idx * 8) as i32);
                        }
                        (kaddr, vaddr)
                    };
                    let call = b.ins().call(
                        f_kapama_yeni,
                        &[fn_ptr_val, env_len_val, kinds_ptr, vals_ptr],
                    );
                    regs[dst.0 as usize] = Some(b.inst_results(call)[0]);
                }
                Inst::ClosureEnvGet {
                    dst,
                    env,
                    index,
                    ty,
                } => {
                    let env_v = regs[env.0 as usize].ok_or("tanımsız yazmaç")?;
                    let vals_ptr = b.ins().load(ptr, MemFlagsData::new(), env_v, 32);
                    let raw = b.ins().load(
                        types::I64,
                        MemFlagsData::new(),
                        vals_ptr,
                        (*index as i32) * 8,
                    );
                    regs[dst.0 as usize] = Some(from_u64(&mut b, raw, *ty));
                }
                Inst::CallIndirect {
                    dst,
                    callee,
                    sig,
                    args,
                } => {
                    let callee_v = regs[callee.0 as usize].ok_or("tanımsız yazmaç")?;
                    let fn_ptr_v = b.ins().load(ptr, MemFlagsData::new(), callee_v, 8);
                    let mut cl_sig = obj.make_signature();
                    cl_sig.params.push(AbiParam::new(ptr));
                    for pt in &sig.params {
                        cl_sig.params.push(AbiParam::new(cl_ty(*pt, ptr)));
                    }
                    if let Some(rt) = sig.ret {
                        cl_sig.returns.push(AbiParam::new(cl_ty(rt, ptr)));
                    }
                    let sig_ref = b.import_signature(cl_sig);
                    let mut call_args = Vec::with_capacity(args.len() + 1);
                    call_args.push(callee_v);
                    for r in args {
                        call_args.push(regs[r.0 as usize].ok_or("tanımsız yazmaç")?);
                    }
                    let call = b.ins().call_indirect(sig_ref, fn_ptr_v, &call_args);
                    if let Some(d) = dst {
                        regs[d.0 as usize] = Some(b.inst_results(call)[0]);
                    }
                }
            }
        }
        match &blk.term {
            Term::Jump(t) => {
                b.ins().jump(blocks[t.0 as usize], &[]);
            }
            Term::Branch { cond, then_, else_ } => {
                let c = regs[cond.0 as usize].ok_or("tanımsız yazmaç")?;
                b.ins().brif(
                    c,
                    blocks[then_.0 as usize],
                    &[],
                    blocks[else_.0 as usize],
                    &[],
                );
            }
            Term::Return => {
                if func.ret.is_some() {
                    b.ins().trap(TrapCode::unwrap_user(2));
                } else {
                    b.ins().return_(&[]);
                }
            }
            Term::ReturnVal(None) => {
                b.ins().return_(&[]);
            }
            Term::ReturnVal(Some(r)) => {
                let v = regs[r.0 as usize].ok_or("tanımsız yazmaç")?;
                b.ins().return_(&[v]);
            }
            Term::ReturnErr => match func.ret {
                None => {
                    b.ins().return_(&[]);
                }
                Some(Ty::I64) => {
                    let z = b.ins().iconst(types::I64, 0);
                    b.ins().return_(&[z]);
                }
                Some(Ty::F64) => {
                    let z = b.ins().f64const(0.0);
                    b.ins().return_(&[z]);
                }
                Some(Ty::Bool) => {
                    let z = b.ins().iconst(types::I8, 0);
                    b.ins().return_(&[z]);
                }
                Some(
                    Ty::Str
                    | Ty::List { .. }
                    | Ty::Dict { .. }
                    | Ty::Json
                    | Ty::HttpResp
                    | Ty::Record(_)
                    | Ty::Enum(_)
                    | Ty::Func
                    | Ty::EnvPtr,
                ) => {
                    let z = b.ins().iconst(ptr, 0);
                    b.ins().return_(&[z]);
                }
            },
        }
    }

    b.seal_all_blocks();
    b.finalize(fcfg);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::str::FromStr;

    #[test]
    fn capraz_hedef_nesne_dosyasi_uretimi() {
        let ir = Module {
            strings: vec!["Merhaba".to_string()],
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
        let targets = [
            ("x86_64-unknown-linux-gnu", &b"\x7fELF"[..]),
            ("aarch64-linux-android", &b"\x7fELF"[..]),
            ("x86_64-pc-windows-gnu", &[][..]),
            ("aarch64-apple-darwin", &[][..]),
            ("aarch64-apple-ios", &[][..]),
        ];
        for (t_str, magic) in targets {
            let triple = Triple::from_str(t_str).unwrap();
            let obj = CraneliftBackend
                .emit_object(&ir, &triple)
                .unwrap_or_else(|e| panic!("{t_str} için nesne üretilemedi: {e}"));
            assert!(!obj.is_empty(), "{t_str} boş nesne üretti");
            if !magic.is_empty() {
                assert!(
                    obj.starts_with(magic),
                    "{t_str} beklenen başlıkla başlamıyor"
                );
            }
        }
    }
}
