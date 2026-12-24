//! KADİR IR: hedefe bağımsız, tipli, temel bloklu ara temsil.

mod lower;
mod verify;

use std::fmt::{self, Write};

pub use lower::lower;
pub use verify::{rpo_order, verify};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ty {
    I64,
    F64,
    Bool,
    /// Opak metin tutamacı.
    Str,
    /// Opak liste tutamacı (`elem_kind`: ABI ELEM_*, `elem_print`: 0=Tam,1=Ondalik,2=Mantik,3=Metin,4=Liste,5=Sozluk).
    List {
        elem_kind: u8,
        elem_print: u8,
    },
    /// Opak sözlük tutamacı.
    Dict {
        key_kind: u8,
        val_kind: u8,
        key_print: u8,
        val_print: u8,
    },
    /// Opak JSON tutamacı (`KadirJson`).
    Json,
    /// Opak HTTP yanıtı tutamacı (`KadirHttpCevap`).
    HttpResp,
    /// Opak kayıt tutamacı (`KadirKayit`).
    Record(u32),
    /// Opak durum (enum/ADT) tutamacı (`KadirDurum`).
    Enum(u32),
    /// Birinci sınıf kapama / iş tutamacı (`KadirKapama`, RC yönetimli).
    Func,
    /// Gizli kapama ortam işaretçisi (ödünç alınmış ham `env_ptr`, RC yok).
    EnvPtr,
}

impl Ty {
    pub fn is_heap(self) -> bool {
        matches!(
            self,
            Ty::Str
                | Ty::List { .. }
                | Ty::Dict { .. }
                | Ty::Json
                | Ty::HttpResp
                | Ty::Record(_)
                | Ty::Enum(_)
                | Ty::Func
        )
    }
}

/// Dolaylı çağrılar için IR fonksiyon imzası.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FuncSig {
    pub params: Vec<Ty>,
    pub ret: Option<Ty>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Reg(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Local(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct BlockId(pub u32);
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct StrId(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinKind {
    IAdd,
    ISub,
    IMul,
    IFloorDiv,
    IRem,
    FAdd,
    FSub,
    FMul,
    FDiv,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpKind {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Inst {
    ConstI {
        dst: Reg,
        v: i64,
    },
    ConstF {
        dst: Reg,
        v: f64,
    },
    ConstB {
        dst: Reg,
        v: bool,
    },
    ConstStr {
        dst: Reg,
        id: StrId,
    },
    Bin {
        dst: Reg,
        op: BinKind,
        a: Reg,
        b: Reg,
        line: u32,
    },
    INeg {
        dst: Reg,
        a: Reg,
        line: u32,
    },
    FNeg {
        dst: Reg,
        a: Reg,
    },
    IToF {
        dst: Reg,
        a: Reg,
    },
    Cmp {
        dst: Reg,
        op: CmpKind,
        ty: Ty,
        a: Reg,
        b: Reg,
    },
    Not {
        dst: Reg,
        a: Reg,
    },
    Load {
        dst: Reg,
        local: Local,
    },
    Store {
        local: Local,
        src: Reg,
    },
    CheckNonNeg {
        a: Reg,
        line: u32,
    },
    Print {
        ty: Ty,
        src: Reg,
    },
    PrintPart {
        ty: Ty,
        src: Reg,
    },
    PrintNewline,
    // --- Bellek (RC) ve Liste ---
    Retain {
        ptr: Reg,
    },
    ReleaseVal {
        ptr: Reg,
    },
    ReleaseLocal {
        local: Local,
    },
    ListNew {
        dst: Reg,
        elem_kind: u8,
        elem_print: u8,
    },
    ListLen {
        dst: Reg,
        list: Reg,
    },
    ListPush {
        list_local: Local,
        item: Reg,
        item_ty: Ty,
    },
    ListGet {
        dst: Reg,
        list: Reg,
        elem_ty: Ty,
        idx1: Reg,
        line: u32,
    },
    ListSetAt {
        list_local: Local,
        idx1: Reg,
        item: Reg,
        item_ty: Ty,
        line: u32,
    },
    ListRemoveAt {
        list_local: Local,
        idx1: Reg,
        line: u32,
    },
    ListRemoveVal {
        list_local: Local,
        item: Reg,
        item_ty: Ty,
        line: u32,
    },
    ListContains {
        dst: Reg,
        list: Reg,
        item: Reg,
        item_ty: Ty,
    },
    ListSort {
        list_local: Local,
        elem_sort: u8,
        descending: bool,
    },
    ListClear {
        list_local: Local,
    },
    RecordNew {
        dst: Reg,
        record_id: u32,
        elem_kinds: Vec<u8>,
    },
    RecordGet {
        dst: Reg,
        rec: Reg,
        field_idx: u32,
        field_ty: Ty,
    },
    RecordSetReg {
        dst: Reg,
        rec: Reg,
        field_idx: u32,
        item: Reg,
        item_ty: Ty,
    },
    RecordUnique {
        dst: Reg,
        rec: Reg,
        record_id: u32,
    },
    RecordOpenChild {
        dst: Reg,
        parent: Reg,
        field_idx: u32,
        child_record_id: u32,
    },
    EnumNew {
        dst: Reg,
        enum_id: u32,
        tag: u16,
        elem_kinds: Vec<u8>,
    },
    EnumSetReg {
        dst: Reg,
        enum_val: Reg,
        field_idx: u32,
        item: Reg,
        item_ty: Ty,
    },
    EnumTag {
        dst: Reg,
        enum_val: Reg,
    },
    EnumField {
        dst: Reg,
        enum_val: Reg,
        field_idx: u32,
        field_ty: Ty,
    },
    /// Fonksiyon parametresini yazmaca yükler.
    ParamGet {
        dst: Reg,
        idx: u32,
    },
    /// Yeni kapama nesnesi oluşturur (`KadirKapama`, yakalanan değerleri ödünç alır).
    ClosureNew {
        dst: Reg,
        func_idx: u32,
        capture_kinds: Vec<u8>,
        captures: Vec<Reg>,
    },
    /// Kapama ortamından yakalanan değeri okur (`env_ptr` üzerinden).
    ClosureEnvGet {
        dst: Reg,
        env: Reg,
        index: u32,
        ty: Ty,
    },
    /// Kapama veya birinci sınıf iş değeri üzerinden dolaylı çağrı.
    CallIndirect {
        dst: Option<Reg>,
        callee: Reg,
        sig: FuncSig,
        args: Vec<Reg>,
    },
    DictNew {
        dst: Reg,
        key_kind: u8,
        val_kind: u8,
        key_print: u8,
        val_print: u8,
    },
    DictLen {
        dst: Reg,
        dict: Reg,
    },
    DictGet {
        dst: Reg,
        dict: Reg,
        val_ty: Ty,
        key: Reg,
        key_ty: Ty,
        line: u32,
    },
    DictSet {
        dict_local: Local,
        key: Reg,
        key_ty: Ty,
        val: Reg,
        val_ty: Ty,
    },
    DictRemove {
        dict_local: Local,
        key: Reg,
        key_ty: Ty,
        line: u32,
    },
    DictContains {
        dst: Reg,
        dict: Reg,
        key: Reg,
        key_ty: Ty,
    },
    DictKeyAt {
        dst: Reg,
        dict: Reg,
        key_ty: Ty,
        idx1: Reg,
        line: u32,
    },
    DictValAt {
        dst: Reg,
        dict: Reg,
        val_ty: Ty,
        idx1: Reg,
        line: u32,
    },
    Ask {
        dst: Reg,
        ty: Ty,
        prompt: Reg,
        var_name: StrId,
        line: u32,
    },
    Call {
        dst: Option<Reg>,
        func_idx: u32,
        args: Vec<(Reg, Ty)>,
    },
    CheckErr {
        dst: Reg,
    },
    TakeErr {
        dst: Reg,
    },
    PrintErrAndExit,
    DepthInc {
        line: u32,
    },
    DepthDec,
    // --- Dosya ve Klasör (4B) ---
    FileRead {
        dst: Reg,
        path: Reg,
        line: u32,
    },
    FileWrite {
        content: Reg,
        path: Reg,
        append: bool,
        line: u32,
    },
    PathDelete {
        path: Reg,
        is_dir: bool,
        line: u32,
    },
    FileCopy {
        src: Reg,
        dst_path: Reg,
        line: u32,
    },
    FileRename {
        old_path: Reg,
        new_path: Reg,
        line: u32,
    },
    DirCreate {
        path: Reg,
        line: u32,
    },
    DirList {
        dst: Reg,
        path: Reg,
        line: u32,
    },
    // --- Metin İşleme (4C) ---
    TextLen {
        dst: Reg,
        text: Reg,
    },
    TextIndex {
        dst: Reg,
        text: Reg,
        idx1: Reg,
        line: u32,
    },
    TextSlice {
        dst: Reg,
        text: Reg,
        bas1: Reg,
        bit1: Reg,
        line: u32,
    },
    TextUpper {
        dst: Reg,
        text: Reg,
    },
    TextLower {
        dst: Reg,
        text: Reg,
    },
    TextTrim {
        dst: Reg,
        text: Reg,
    },
    TextConcat {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    TextContains {
        dst: Reg,
        text: Reg,
        needle: Reg,
    },
    TextStartsWith {
        dst: Reg,
        text: Reg,
        prefix: Reg,
    },
    TextEndsWith {
        dst: Reg,
        text: Reg,
        suffix: Reg,
    },
    TextReplace {
        dst: Reg,
        text: Reg,
        old: Reg,
        new: Reg,
    },
    TextSplit {
        dst: Reg,
        text: Reg,
        sep: Reg,
    },
    // --- Tarih ve Saat (4D) ---
    NowDate {
        dst: Reg,
    },
    NowTime {
        dst: Reg,
    },
    TimeZone {
        dst: Reg,
    },
    MonotonicMs {
        dst: Reg,
    },
    DateAddDays {
        dst: Reg,
        date: Reg,
        days: Reg,
        line: u32,
    },
    TimeAddHours {
        dst: Reg,
        time: Reg,
        hours: Reg,
        line: u32,
    },
    DateDiffDays {
        dst: Reg,
        t1: Reg,
        t2: Reg,
        line: u32,
    },
    // --- JSON (5B) ---
    JsonParse {
        dst: Reg,
        text: Reg,
        line: u32,
    },
    JsonEmptyObj {
        dst: Reg,
    },
    JsonEmptyArr {
        dst: Reg,
    },
    JsonValid {
        dst: Reg,
        text: Reg,
    },
    JsonStringify {
        dst: Reg,
        json: Reg,
    },
    JsonField {
        dst: Reg,
        json: Reg,
        key: Reg,
        line: u32,
    },
    JsonArrayAt {
        dst: Reg,
        json: Reg,
        idx1: Reg,
        line: u32,
    },
    JsonSetField {
        json_local: Local,
        key: Reg,
        val: Reg,
        val_ty: Ty,
        line: u32,
    },
    JsonPush {
        json_local: Local,
        val: Reg,
        val_ty: Ty,
        line: u32,
    },
    JsonRemove {
        json_local: Local,
        key: Reg,
        line: u32,
    },
    JsonLen {
        dst: Reg,
        json: Reg,
    },
    JsonContains {
        dst: Reg,
        json: Reg,
        key: Reg,
    },
    // --- Web / HTTP / WebSocket (5C-5E) ---
    HttpRequest {
        dst: Reg,
        method: Reg,
        url: Reg,
        body: Option<Reg>,
        ct: Option<Reg>,
        line: u32,
    },
    HttpRespStatus {
        dst: Reg,
        resp: Reg,
    },
    HttpRespBody {
        dst: Reg,
        resp: Reg,
    },
    HttpServerNew {
        dst: Reg,
    },
    HttpRoute {
        server: Reg,
        method: Reg,
        path: Reg,
        handler_func_idx: u32,
    },
    HttpReqBody {
        dst: Reg,
        istek: Reg,
    },
    HttpReqPath {
        dst: Reg,
        istek: Reg,
    },
    HttpReply {
        istek: Reg,
        status: Reg,
        body: Reg,
        ct: Reg,
    },
    HttpServeBg {
        dst_port: Reg,
        server: Reg,
        port: Reg,
        line: u32,
    },
    HttpServeWait {
        server: Reg,
        port: Reg,
        line: u32,
    },
    HttpServerStop {
        server: Reg,
    },
    WsConnect {
        dst: Reg,
        url: Reg,
        line: u32,
    },
    WsSend {
        conn: Reg,
        msg: Reg,
        line: u32,
    },
    WsRecv {
        dst: Reg,
        conn: Reg,
        line: u32,
    },
    WsClose {
        conn: Reg,
    },
    // --- Veritabanı (5F) ---
    DbConnect {
        dst: Reg,
        path: Reg,
        line: u32,
    },
    DbExec {
        db: Reg,
        sql: Reg,
        params: Option<Reg>,
        line: u32,
    },
    DbQuery {
        dst: Reg,
        db: Reg,
        sql: Reg,
        params: Option<Reg>,
        line: u32,
    },
    DbTx {
        db: Reg,
        op: u8,
        line: u32,
    },
    DbClose {
        db: Reg,
    },
    // --- GUI ve Yaşam Döngüsü (6C/6F) ---
    GuiInit {
        name: Option<Reg>,
    },
    GuiWindowProp {
        title: Option<Reg>,
        width: Option<Reg>,
        height: Option<Reg>,
    },
    GuiAddLabel {
        text: Reg,
    },
    GuiAddButton {
        text: Reg,
    },
    GuiAddTextInput {
        name: Reg,
        hint: Option<Reg>,
    },
    GuiAddCheckbox {
        text: Reg,
    },
    GuiOnClick {
        button: Reg,
        handler_func_idx: u32,
    },
    GuiLifecycle {
        kind: u8,
        handler_func_idx: u32,
    },
    GuiMessage {
        msg: Reg,
    },
    GuiReadInput {
        dst: Reg,
        name: Reg,
    },
    GuiRun,
    // --- Oyun Motoru (7B-7G) ---
    GameNew,
    GameWindowProp {
        title: Option<Reg>,
        width: Option<Reg>,
        height: Option<Reg>,
    },
    GameEntity {
        name: Reg,
        x: Reg,
        y: Reg,
        w: Reg,
        h: Reg,
        color: Reg,
    },
    GameLoop {
        handler_func_idx: u32,
    },
    GameClear {
        color: Reg,
    },
    GameDrawEntity {
        name: Reg,
    },
    GameDrawText {
        text: Reg,
        x: Reg,
        y: Reg,
    },
    GameMoveEntity {
        name: Reg,
        dx: Reg,
        dy: Reg,
    },
    GameKeyDown {
        dst: Reg,
        key: Reg,
    },
    GameCollide {
        dst: Reg,
        a: Reg,
        b: Reg,
    },
    GameDeltaTime {
        dst: Reg,
    },
    GamePlaySound {
        sound: Reg,
    },
    GameStart,
    GameStop,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Term {
    Jump(BlockId),
    Branch {
        cond: Reg,
        then_: BlockId,
        else_: BlockId,
    },
    Return,
    ReturnVal(Option<Reg>),
    /// Hata yayılımında işten dönüş (dönüş değeri varsa sıfır/dummy; çağıran `CheckErr` ile atlar).
    ReturnErr,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub insts: Vec<Inst>,
    pub term: Term,
}

#[derive(Clone, Debug)]
pub struct Func {
    pub name: String,
    pub params: Vec<Ty>,
    pub ret: Option<Ty>,
    pub closure_env: Vec<Ty>,
    pub locals: Vec<Ty>,
    pub regs: Vec<Ty>,
    pub blocks: Vec<Block>,
}

#[derive(Clone, Debug)]
pub struct Module {
    pub strings: Vec<String>,
    pub funcs: Vec<Func>,
    pub main: Func,
}

impl fmt::Display for Ty {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ty::I64 => f.write_str("i64"),
            Ty::F64 => f.write_str("f64"),
            Ty::Bool => f.write_str("bool"),
            Ty::Str => f.write_str("metin"),
            Ty::List { elem_kind, .. } => write!(f, "liste({elem_kind})"),
            Ty::Dict {
                key_kind, val_kind, ..
            } => write!(f, "sözlük({key_kind},{val_kind})"),
            Ty::Json => f.write_str("json"),
            Ty::HttpResp => f.write_str("http_cevap"),
            Ty::Record(id) => write!(f, "kayıt({id})"),
            Ty::Enum(id) => write!(f, "durum({id})"),
            Ty::Func => f.write_str("iş"),
            Ty::EnvPtr => f.write_str("env_ptr"),
        }
    }
}

pub fn print(m: &Module) -> String {
    let mut s = String::new();
    for (i, t) in m.strings.iter().enumerate() {
        let _ = writeln!(s, "metin ${i} = {t:?}");
    }
    for f in m.funcs.iter().chain(std::iter::once(&m.main)) {
        let _ = writeln!(s, "iş {} {{", f.name);
        for (i, t) in f.locals.iter().enumerate() {
            let _ = writeln!(s, "  yuva l{i}: {t}");
        }
        for (bi, b) in f.blocks.iter().enumerate() {
            let _ = writeln!(s, "b{bi}:");
            for inst in &b.insts {
                let _ = writeln!(s, "  {}", fmt_inst(inst));
            }
            let _ = writeln!(
                s,
                "  {}",
                match &b.term {
                    Term::Jump(t) => format!("git b{}", t.0),
                    Term::Branch { cond, then_, else_ } =>
                        format!("dal r{} ? b{} : b{}", cond.0, then_.0, else_.0),
                    Term::Return => "dön".to_string(),
                    Term::ReturnVal(None) => "dön_boş".to_string(),
                    Term::ReturnVal(Some(r)) => format!("dön r{}", r.0),
                    Term::ReturnErr => "dön_hata".to_string(),
                }
            );
        }
        s.push_str("}\n");
    }
    s
}

fn fmt_inst(i: &Inst) -> String {
    use Inst::*;
    match i {
        ConstI { dst, v } => format!("r{} = sabit_tam {v}", dst.0),
        ConstF { dst, v } => format!("r{} = sabit_ondalık {v:?}", dst.0),
        ConstB { dst, v } => format!("r{} = sabit_mantık {v}", dst.0),
        ConstStr { dst, id } => format!("r{} = sabit_metin ${}", dst.0, id.0),
        Bin {
            dst,
            op,
            a,
            b,
            line,
        } => format!("r{} = {op:?} r{}, r{}   ; satır {line}", dst.0, a.0, b.0),
        INeg { dst, a, line } => format!("r{} = INeg r{}   ; satır {line}", dst.0, a.0),
        FNeg { dst, a } => format!("r{} = FNeg r{}", dst.0, a.0),
        IToF { dst, a } => format!("r{} = tam_ondalığa r{}", dst.0, a.0),
        Cmp { dst, op, ty, a, b } => {
            format!("r{} = karşılaştır_{ty} {op:?} r{}, r{}", dst.0, a.0, b.0)
        }
        Not { dst, a } => format!("r{} = değil r{}", dst.0, a.0),
        Load { dst, local } => format!("r{} = oku l{}", dst.0, local.0),
        Store { local, src } => format!("yaz l{}, r{}", local.0, src.0),
        CheckNonNeg { a, line } => format!("denetle_negatif_değil r{}   ; satır {line}", a.0),
        Print { ty, src } => format!("yazdır_{ty} r{}", src.0),
        PrintPart { ty, src } => format!("yaz_parça_{ty} r{}", src.0),
        PrintNewline => "yaz_satır_sonu".to_string(),
        Retain { ptr } => format!("tut r{}", ptr.0),
        ReleaseVal { ptr } => format!("bırak r{}", ptr.0),
        ReleaseLocal { local } => format!("bırak_yuva l{}", local.0),
        ListNew { dst, elem_kind, .. } => format!("r{} = yeni_liste({elem_kind})", dst.0),
        ListLen { dst, list } => format!("r{} = liste_uzunluk r{}", dst.0, list.0),
        ListPush {
            list_local, item, ..
        } => format!("liste_ekle l{}, r{}", list_local.0, item.0),
        ListGet {
            dst, list, idx1, ..
        } => format!("r{} = liste_al r{}, r{}", dst.0, list.0, idx1.0),
        ListSetAt {
            list_local,
            idx1,
            item,
            ..
        } => format!("liste_ayarla l{}, r{}, r{}", list_local.0, idx1.0, item.0),
        ListRemoveAt {
            list_local, idx1, ..
        } => format!("liste_çıkar_sıra l{}, r{}", list_local.0, idx1.0),
        ListRemoveVal {
            list_local, item, ..
        } => format!("liste_çıkar_değer l{}, r{}", list_local.0, item.0),
        ListContains {
            dst, list, item, ..
        } => format!("r{} = liste_var_mı r{}, r{}", dst.0, list.0, item.0),
        ListSort {
            list_local,
            descending,
            ..
        } => format!("liste_sırala l{} (azalan={descending})", list_local.0),
        ListClear { list_local } => format!("liste_boşalt l{}", list_local.0),
        RecordNew { dst, record_id, .. } => format!("r{} = yeni_kayıt({record_id})", dst.0),
        RecordGet {
            dst,
            rec,
            field_idx,
            ..
        } => format!("r{} = kayıt_al r{}.{field_idx}", dst.0, rec.0),
        RecordSetReg {
            dst,
            rec,
            field_idx,
            item,
            ..
        } => format!("r{} = kayıt_yaz r{}.{field_idx}, r{}", dst.0, rec.0, item.0),
        RecordUnique { dst, rec, .. } => format!("r{} = kayıt_benzersiz r{}", dst.0, rec.0),
        RecordOpenChild {
            dst,
            parent,
            field_idx,
            ..
        } => format!("r{} = kayıt_alt_aç r{}.{field_idx}", dst.0, parent.0),
        EnumNew {
            dst, enum_id, tag, ..
        } => format!("r{} = yeni_durum({enum_id}, #{tag})", dst.0),
        EnumSetReg {
            dst,
            enum_val,
            field_idx,
            item,
            ..
        } => format!(
            "r{} = durum_yaz r{}.{field_idx}, r{}",
            dst.0, enum_val.0, item.0
        ),
        EnumTag { dst, enum_val } => format!("r{} = durum_etiketi r{}", dst.0, enum_val.0),
        EnumField {
            dst,
            enum_val,
            field_idx,
            ..
        } => format!("r{} = durum_al r{}.{field_idx}", dst.0, enum_val.0),
        DictNew {
            dst,
            key_kind,
            val_kind,
            ..
        } => format!("r{} = yeni_sözlük({key_kind},{val_kind})", dst.0),
        DictLen { dst, dict } => format!("r{} = sözlük_uzunluk r{}", dst.0, dict.0),
        DictGet { dst, dict, key, .. } => format!("r{} = sözlük_al r{}, r{}", dst.0, dict.0, key.0),
        DictSet {
            dict_local,
            key,
            val,
            ..
        } => format!("sözlük_ayarla l{}, r{}, r{}", dict_local.0, key.0, val.0),
        DictRemove {
            dict_local, key, ..
        } => format!("sözlük_çıkar l{}, r{}", dict_local.0, key.0),
        DictContains { dst, dict, key, .. } => {
            format!("r{} = sözlük_var_mı r{}, r{}", dst.0, dict.0, key.0)
        }
        DictKeyAt {
            dst, dict, idx1, ..
        } => format!("r{} = sözlük_anahtar r{}, r{}", dst.0, dict.0, idx1.0),
        DictValAt {
            dst, dict, idx1, ..
        } => format!("r{} = sözlük_değer r{}, r{}", dst.0, dict.0, idx1.0),
        Ask {
            dst, ty, prompt, ..
        } => format!("r{} = sor_{ty} r{}", dst.0, prompt.0),
        Call {
            dst,
            func_idx,
            args,
        } => {
            let arg_s: Vec<String> = args.iter().map(|(r, _)| format!("r{}", r.0)).collect();
            match dst {
                Some(d) => format!("r{} = çağır f{func_idx}({})", d.0, arg_s.join(", ")),
                None => format!("çağır f{func_idx}({})", arg_s.join(", ")),
            }
        }
        CheckErr { dst } => format!("r{} = hata_var_mı", dst.0),
        TakeErr { dst } => format!("r{} = hatayı_al", dst.0),
        PrintErrAndExit => "hata_yaz_ve_çık".to_string(),
        DepthInc { line } => format!("derinlik_artır   ; satır {line}"),
        DepthDec => "derinlik_azalt".to_string(),
        FileRead { dst, path, line } => {
            format!("r{} = dosya_oku r{}   ; satır {line}", dst.0, path.0)
        }
        FileWrite {
            content,
            path,
            append,
            line,
        } => {
            let op = if *append { "dosya_ekle" } else { "dosya_yaz" };
            format!("{op} r{}, r{}   ; satır {line}", content.0, path.0)
        }
        PathDelete { path, is_dir, line } => {
            let op = if *is_dir { "klasör_sil" } else { "dosya_sil" };
            format!("{op} r{}   ; satır {line}", path.0)
        }
        FileCopy {
            src,
            dst_path,
            line,
        } => {
            format!("dosya_kopyala r{}, r{}   ; satır {line}", src.0, dst_path.0)
        }
        FileRename {
            old_path,
            new_path,
            line,
        } => format!("adlandır r{}, r{}   ; satır {line}", old_path.0, new_path.0),
        DirCreate { path, line } => format!("klasör_oluştur r{}   ; satır {line}", path.0),
        DirList { dst, path, line } => {
            format!("r{} = klasör_listele r{}   ; satır {line}", dst.0, path.0)
        }
        TextLen { dst, text } => format!("r{} = metin_uzunluk r{}", dst.0, text.0),
        TextIndex {
            dst,
            text,
            idx1,
            line,
        } => format!(
            "r{} = metin_karakter r{}, r{}   ; satır {line}",
            dst.0, text.0, idx1.0
        ),
        TextSlice {
            dst,
            text,
            bas1,
            bit1,
            line,
        } => format!(
            "r{} = metin_parça r{}, r{}..r{}   ; satır {line}",
            dst.0, text.0, bas1.0, bit1.0
        ),
        TextUpper { dst, text } => format!("r{} = metin_büyüt r{}", dst.0, text.0),
        TextLower { dst, text } => format!("r{} = metin_küçült r{}", dst.0, text.0),
        TextTrim { dst, text } => format!("r{} = metin_kırp r{}", dst.0, text.0),
        TextConcat { dst, a, b } => format!("r{} = metin_birleştir r{}, r{}", dst.0, a.0, b.0),
        TextContains { dst, text, needle } => {
            format!("r{} = metin_içeriyor_mu r{}, r{}", dst.0, text.0, needle.0)
        }
        TextStartsWith { dst, text, prefix } => {
            format!("r{} = metin_başlıyor_mu r{}, r{}", dst.0, text.0, prefix.0)
        }
        TextEndsWith { dst, text, suffix } => {
            format!("r{} = metin_bitiyor_mu r{}, r{}", dst.0, text.0, suffix.0)
        }
        TextReplace {
            dst,
            text,
            old,
            new,
        } => format!(
            "r{} = metin_değiştir r{}, r{}, r{}",
            dst.0, text.0, old.0, new.0
        ),
        TextSplit { dst, text, sep } => format!("r{} = metin_böl r{}, r{}", dst.0, text.0, sep.0),
        NowDate { dst } => format!("r{} = şu_anki_tarih", dst.0),
        NowTime { dst } => format!("r{} = şu_anki_saat", dst.0),
        TimeZone { dst } => format!("r{} = zaman_dilimi", dst.0),
        MonotonicMs { dst } => format!("r{} = monotonik_ms", dst.0),
        DateAddDays {
            dst,
            date,
            days,
            line,
        } => format!(
            "r{} = tarihe_gün_ekle r{}, r{}   ; satır {line}",
            dst.0, date.0, days.0
        ),
        TimeAddHours {
            dst,
            time,
            hours,
            line,
        } => format!(
            "r{} = saate_saat_ekle r{}, r{}   ; satır {line}",
            dst.0, time.0, hours.0
        ),
        DateDiffDays { dst, t1, t2, line } => {
            format!(
                "r{} = tarih_farkı r{}, r{}   ; satır {line}",
                dst.0, t1.0, t2.0
            )
        }
        JsonParse { dst, text, line } => {
            format!("r{} = json_çöz r{}   ; satır {line}", dst.0, text.0)
        }
        JsonEmptyObj { dst } => format!("r{} = json_boş_nesne", dst.0),
        JsonEmptyArr { dst } => format!("r{} = json_boş_dizi", dst.0),
        JsonValid { dst, text } => format!("r{} = json_geçerli_mi r{}", dst.0, text.0),
        JsonStringify { dst, json } => format!("r{} = json_metne r{}", dst.0, json.0),
        JsonField {
            dst,
            json,
            key,
            line,
        } => {
            format!(
                "r{} = json_alan r{}, r{}   ; satır {line}",
                dst.0, json.0, key.0
            )
        }
        JsonArrayAt {
            dst,
            json,
            idx1,
            line,
        } => format!(
            "r{} = json_dizi_al r{}, r{}   ; satır {line}",
            dst.0, json.0, idx1.0
        ),
        JsonSetField {
            json_local,
            key,
            val,
            line,
            ..
        } => format!(
            "json_alan_ayarla l{}, r{}, r{}   ; satır {line}",
            json_local.0, key.0, val.0
        ),
        JsonPush {
            json_local,
            val,
            line,
            ..
        } => format!("json_ekle l{}, r{}   ; satır {line}", json_local.0, val.0),
        JsonRemove {
            json_local,
            key,
            line,
        } => format!("json_çıkar l{}, r{}   ; satır {line}", json_local.0, key.0),
        JsonLen { dst, json } => format!("r{} = json_uzunluk r{}", dst.0, json.0),
        JsonContains { dst, json, key } => {
            format!("r{} = json_var_mı r{}, r{}", dst.0, json.0, key.0)
        }
        HttpRequest {
            dst,
            method,
            url,
            line,
            ..
        } => {
            format!(
                "r{} = http_istek r{}, r{}   ; satır {line}",
                dst.0, method.0, url.0
            )
        }
        HttpRespStatus { dst, resp } => format!("r{} = http_durum r{}", dst.0, resp.0),
        HttpRespBody { dst, resp } => format!("r{} = http_içerik r{}", dst.0, resp.0),
        HttpServerNew { dst } => format!("r{} = sunucu_yeni", dst.0),
        HttpRoute {
            server,
            method,
            path,
            handler_func_idx,
        } => {
            format!(
                "sunucu_rota r{}, r{}, r{}, f{handler_func_idx}",
                server.0, method.0, path.0
            )
        }
        HttpReqBody { dst, istek } => format!("r{} = istek_gövde r{}", dst.0, istek.0),
        HttpReqPath { dst, istek } => format!("r{} = istek_yol r{}", dst.0, istek.0),
        HttpReply {
            istek,
            status,
            body,
            ..
        } => {
            format!("istek_yanıt r{}, r{}, r{}", istek.0, status.0, body.0)
        }
        HttpServeBg {
            dst_port,
            server,
            port,
            line,
        } => {
            format!(
                "r{} = sunucu_başlat_ap r{}, r{}   ; satır {line}",
                dst_port.0, server.0, port.0
            )
        }
        HttpServeWait { server, port, line } => {
            format!(
                "sunucu_başlat_bekle r{}, r{}   ; satır {line}",
                server.0, port.0
            )
        }
        HttpServerStop { server } => format!("sunucu_durdur r{}", server.0),
        WsConnect { dst, url, line } => {
            format!("r{} = ws_bağlan r{}   ; satır {line}", dst.0, url.0)
        }
        WsSend { conn, msg, line } => format!("ws_gönder r{}, r{}   ; satır {line}", conn.0, msg.0),
        WsRecv { dst, conn, line } => format!("r{} = ws_al r{}   ; satır {line}", dst.0, conn.0),
        WsClose { conn } => format!("ws_kapat r{}", conn.0),
        DbConnect { dst, path, line } => {
            format!("r{} = db_bağlan r{}   ; satır {line}", dst.0, path.0)
        }
        DbExec { db, sql, line, .. } => {
            format!("db_çalıştır r{}, r{}   ; satır {line}", db.0, sql.0)
        }
        DbQuery {
            dst, db, sql, line, ..
        } => {
            format!(
                "r{} = db_sorgula r{}, r{}   ; satır {line}",
                dst.0, db.0, sql.0
            )
        }
        DbTx { db, op, line } => format!("db_işlem({op}) r{}   ; satır {line}", db.0),
        DbClose { db } => format!("db_kapat r{}", db.0),
        GuiInit { .. } => "gui_başlat".to_string(),
        GuiWindowProp { .. } => "gui_pencere_ayarla".to_string(),
        GuiAddLabel { text } => format!("gui_yazı_ekle r{}", text.0),
        GuiAddButton { text } => format!("gui_düğme_ekle r{}", text.0),
        GuiAddTextInput { name, .. } => format!("gui_metin_alanı r{}", name.0),
        GuiAddCheckbox { text } => format!("gui_onay_kutusu r{}", text.0),
        GuiOnClick {
            button,
            handler_func_idx,
        } => {
            format!("gui_tıkla r{}, f{handler_func_idx}", button.0)
        }
        GuiLifecycle {
            kind,
            handler_func_idx,
        } => {
            format!("gui_yaşam({kind}) f{handler_func_idx}")
        }
        GuiMessage { msg } => format!("gui_mesaj r{}", msg.0),
        GuiReadInput { dst, name } => format!("r{} = gui_alan_oku r{}", dst.0, name.0),
        GuiRun => "gui_göster".to_string(),
        GameNew => "oyun_yeni".to_string(),
        GameWindowProp { .. } => "oyun_pencere".to_string(),
        GameEntity { name, .. } => format!("oyun_varlık r{}", name.0),
        GameLoop { handler_func_idx } => format!("oyun_kare f{handler_func_idx}"),
        GameClear { color } => format!("oyun_temizle r{}", color.0),
        GameDrawEntity { name } => format!("oyun_çiz r{}", name.0),
        GameDrawText { text, .. } => format!("oyun_metin_çiz r{}", text.0),
        GameMoveEntity { name, dx, dy } => {
            format!("oyun_taşı r{}, r{}, r{}", name.0, dx.0, dy.0)
        }
        GameKeyDown { dst, key } => format!("r{} = oyun_tuş r{}", dst.0, key.0),
        GameCollide { dst, a, b } => format!("r{} = oyun_çarpışma r{}, r{}", dst.0, a.0, b.0),
        GameDeltaTime { dst } => format!("r{} = oyun_geçen_süre", dst.0),
        GamePlaySound { sound } => format!("oyun_ses r{}", sound.0),
        GameStart => "oyun_başlat".to_string(),
        GameStop => "oyun_durdur".to_string(),
        ParamGet { dst, idx } => format!("r{} = param_oku p{idx}", dst.0),
        ClosureNew {
            dst,
            func_idx,
            captures,
            ..
        } => {
            let cs = captures
                .iter()
                .map(|r| format!("r{}", r.0))
                .collect::<Vec<_>>()
                .join(", ");
            format!("r{} = kapama_yeni f{func_idx} [{cs}]", dst.0)
        }
        ClosureEnvGet {
            dst, env, index, ..
        } => {
            format!("r{} = kapama_ortam_oku r{}[{index}]", dst.0, env.0)
        }
        CallIndirect {
            dst, callee, args, ..
        } => {
            let a = args
                .iter()
                .map(|r| format!("r{}", r.0))
                .collect::<Vec<_>>()
                .join(", ");
            match dst {
                Some(d) => format!("r{} = dolaylı_çağır r{}({a})", d.0, callee.0),
                None => format!("dolaylı_çağır r{}({a})", callee.0),
            }
        }
    }
}
