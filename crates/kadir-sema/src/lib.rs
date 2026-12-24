//! Anlam ve tip denetimi: AST → tipli AST (TAST).
//!
//! Kurallar (bkz. docs/TYPE-SYSTEM.md §8):
//! * `olsun` yalnızca yeni değişken yaratır; ad görünür herhangi bir kapsamda varsa hata (gölgeleme yok).
//! * `artık … olsun` yalnızca günceller; ad yoksa hata; tür değişmez.
//! * `artır`/`azalt` ve liste/sözlük ekleri Türkçe ek motoruyla kapsam üzerinden çözülür.
//! * Bölüm sonunda o bölümde tanımlanan adlar yok olur.
//! * `döngüden çık.` ve `sonrakine geç.` yalnızca döngü içinde geçerlidir.

use kadir_diagnostics::{Diagnostic, Phase, SourceMap, Span};
use kadir_morphology::{self as morph, Case, ResolveResult};
use kadir_syntax::ast::*;
use std::collections::HashMap;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Ty {
    Tam,
    Ondalik,
    Metin,
    Mantik,
    Liste(Box<Ty>),
    Sozluk(Box<Ty>, Box<Ty>),
    Json,
    HttpResp,
    WsConn,
    DbConn,
    Kayit(u32),
    Enum(u32),
    Is {
        params: Vec<Ty>,
        ret: Option<Box<Ty>>,
    },
    /// Boş liste/sözlük gibi henüz eleman türü belirlenmemiş yer tutucu.
    Bilinmeyen,
    /// Hata zehri: art arda hata üretmemek için.
    Hata,
}

#[derive(Clone, Debug)]
pub struct RecordFieldSchema {
    pub name: String,
    pub key: String,
    pub ty: Ty,
}

#[derive(Clone, Debug)]
pub struct RecordSchema {
    pub id: u32,
    pub name: String,
    pub key: String,
    pub fields: Vec<RecordFieldSchema>,
}

#[derive(Clone, Debug)]
pub struct ImportedModule {
    pub unit_id: String,
    pub alias_key: String,
    pub display_name: String,
    pub program: Program,
    /// `kullan` takma adından (`alias_key`) hedef birimin `unit_id`'sine eşleme (yalıtılmış kapsam).
    pub visible_imports: HashMap<String, String>,
}

impl Ty {
    pub fn ad(&self) -> String {
        match self {
            Ty::Tam => "tam sayı".into(),
            Ty::Ondalik => "ondalıklı sayı".into(),
            Ty::Metin => "metin".into(),
            Ty::Mantik => "doğru/yanlış değeri".into(),
            Ty::Liste(ic) => {
                if **ic == Ty::Bilinmeyen {
                    "boş liste".into()
                } else {
                    format!("{} listesi", ic.ad())
                }
            }
            Ty::Sozluk(k, v) => {
                if **k == Ty::Bilinmeyen || **v == Ty::Bilinmeyen {
                    "boş sözlük".into()
                } else {
                    format!("{} -> {} sözlüğü", k.ad(), v.ad())
                }
            }
            Ty::Json => "JSON".into(),
            Ty::HttpResp => "HTTP yanıtı".into(),
            Ty::WsConn => "WebSocket bağlantısı".into(),
            Ty::DbConn => "veritabanı bağlantısı".into(),
            Ty::Kayit(id) => format!("kayıt(#{id})"),
            Ty::Enum(id) => format!("durum(#{id})"),
            Ty::Is { params, ret } => {
                let ps: Vec<String> = params.iter().map(|p| p.ad()).collect();
                let rs = ret
                    .as_ref()
                    .map(|r| r.ad())
                    .unwrap_or_else(|| "yok".to_string());
                format!("({} -> {rs})", ps.join(", "))
            }
            Ty::Bilinmeyen => "belirsiz tür".into(),
            Ty::Hata => "hatalı değer".into(),
        }
    }
    fn sayisal(&self) -> bool {
        matches!(self, Ty::Tam | Ty::Ondalik)
    }
    pub fn is_heap(&self) -> bool {
        matches!(
            self,
            Ty::Metin
                | Ty::Liste(_)
                | Ty::Sozluk(_, _)
                | Ty::Json
                | Ty::HttpResp
                | Ty::Kayit(_)
                | Ty::Enum(_)
                | Ty::Is { .. }
        )
    }
}

#[derive(Clone, Debug)]
pub struct EnumVariantSchema {
    pub tag: u16,
    pub name: String,
    pub key: String,
    pub fields: Vec<RecordFieldSchema>,
}

#[derive(Clone, Debug)]
pub struct EnumSchema {
    pub id: u32,
    pub name: String,
    pub key: String,
    pub variants: Vec<EnumVariantSchema>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct VarId(pub u32);

#[derive(Clone, Debug)]
pub struct VarInfo {
    pub name: String,
    pub ty: Ty,
    pub readonly: bool,
    pub is_const: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TBin {
    Add,
    Sub,
    Mul,
    Div,
    FloorDiv,
    Rem,
    And,
    Or,
}

#[derive(Clone, Debug)]
pub enum TTemplatePart {
    Lit(String),
    Var(VarId, Ty),
    Capture(u32, Ty),
}

#[derive(Clone, Debug)]
pub struct TExpr {
    pub kind: TExprKind,
    pub ty: Ty,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TExprKind {
    Int(i64),
    Float(f64),
    Str(String),
    Bool(bool),
    Var(VarId),
    CaptureGet {
        index: u32,
    },
    Closure {
        func_idx: u32,
        captures: Vec<TExpr>,
    },
    EmptyList,
    EmptyDict,
    EmptyJsonObj,
    EmptyJsonArr,
    JsonValid(Box<TExpr>),
    JsonField {
        target: Box<TExpr>,
        key: Box<TExpr>,
    },
    JsonArrayAt {
        target: Box<TExpr>,
        index: Box<TExpr>,
    },
    JsonLen(VarId),
    JsonContains {
        container: VarId,
        key: Box<TExpr>,
    },
    HttpReqBody,
    HttpReqPath,
    GuiReadInput(Box<TExpr>),
    GameKeyDown(Box<TExpr>),
    GameCollide(String, String),
    GameDeltaTime,
    ListLit(Vec<TExpr>),
    Index {
        target: Box<TExpr>,
        index: Box<TExpr>,
    },
    DictIndex {
        target: Box<TExpr>,
        key: Box<TExpr>,
    },
    ListLen(VarId),
    DictLen(VarId),
    TextLen(VarId),
    TextIndex {
        target: Box<TExpr>,
        index: Box<TExpr>,
    },
    Contains {
        container: VarId,
        item: Box<TExpr>,
    },
    DictContains {
        container: VarId,
        key: Box<TExpr>,
    },
    TextContains {
        container: VarId,
        needle: Box<TExpr>,
    },
    TextStartsWith {
        text: Box<TExpr>,
        prefix: Box<TExpr>,
    },
    TextEndsWith {
        text: Box<TExpr>,
        suffix: Box<TExpr>,
    },
    TextSlice {
        text: VarId,
        start: Box<TExpr>,
        end: Box<TExpr>,
    },
    TextConcat(Box<TExpr>, Box<TExpr>),
    MonotonicMs,
    Neg(Box<TExpr>),
    Not(Box<TExpr>),
    IntToFloat(Box<TExpr>),
    Bin(TBin, Box<TExpr>, Box<TExpr>),
    /// `operand` türü: karşılaştırılan işlenenlerin (aynı) türü.
    Cmp(CmpOp, Ty, Box<TExpr>, Box<TExpr>),
    RecordNew {
        record_id: u32,
        field_types: Vec<Ty>,
        values: Vec<TExpr>,
    },
    RecordFieldGet {
        target: Box<TExpr>,
        field_idx: u32,
        field_ty: Ty,
    },
    EnumNew {
        enum_id: u32,
        tag: u16,
        field_types: Vec<Ty>,
        values: Vec<TExpr>,
    },
}

#[derive(Clone, Debug)]
pub struct TStmt {
    pub kind: TStmtKind,
    pub span: Span,
}

#[derive(Clone, Debug)]
pub enum TPatternKind {
    Wildcard,
    Bind {
        var: VarId,
        ty: Ty,
    },
    EnumVariant {
        enum_id: u32,
        tag: u16,
        fields: Vec<(u32, Ty, TPattern)>,
    },
}

#[derive(Clone, Debug)]
pub struct TPattern {
    pub kind: TPatternKind,
    pub ty: Ty,
}

#[derive(Clone, Debug)]
pub struct TMatchArm {
    pub pattern: TPattern,
    pub body: Vec<TStmt>,
}

#[derive(Clone, Debug)]
pub enum TStmtKind {
    /// İlk değer ataması (yeni değişken).
    Define(VarId, TExpr),
    Update(VarId, TExpr),
    Say(TExpr),
    SayTemplate(Vec<TTemplatePart>),
    If {
        arms: Vec<(TExpr, Vec<TStmt>)>,
        otherwise: Option<Vec<TStmt>>,
    },
    Match {
        scrutinee: TExpr,
        arms: Vec<TMatchArm>,
    },
    RepeatCount {
        count: TExpr,
        body: Vec<TStmt>,
    },
    RepeatWhile {
        cond: TExpr,
        body: Vec<TStmt>,
    },
    Break,
    Continue,
    ListPush {
        target: VarId,
        item: TExpr,
    },
    ListRemoveVal {
        target: VarId,
        item: TExpr,
    },
    ListRemoveAt {
        target: VarId,
        index: TExpr,
    },
    ListSetAt {
        target: VarId,
        index: TExpr,
        value: TExpr,
    },
    ListSort {
        target: VarId,
        descending: bool,
    },
    ListClear {
        target: VarId,
    },
    ForEach {
        container: VarId,
        var: VarId,
        body: Vec<TStmt>,
    },
    DictSet {
        target: VarId,
        key: TExpr,
        value: TExpr,
    },
    DictRemove {
        target: VarId,
        key: TExpr,
    },
    DictForEach {
        container: VarId,
        key_var: VarId,
        val_var: VarId,
        body: Vec<TStmt>,
    },
    Ask {
        prompt: TExpr,
        target: VarId,
        var_name: String,
        kind: AskKind,
    },
    FuncCall {
        func_idx: u32,
        args: Vec<TExpr>,
        result_into: Option<VarId>,
    },
    CallIndirect {
        callee: TExpr,
        params: Vec<Ty>,
        ret: Option<Ty>,
        args: Vec<TExpr>,
        result_into: Option<VarId>,
    },
    ListFilter {
        target: VarId,
        pred: TExpr,
        result_into: VarId,
    },
    ListMap {
        target: VarId,
        mapper: TExpr,
        result_into: VarId,
    },
    ListFold {
        target: VarId,
        init: TExpr,
        folder: TExpr,
        result_into: VarId,
    },
    Return(Option<TExpr>),
    Try {
        try_body: Vec<TStmt>,
        err_var: VarId,
        catch_body: Vec<TStmt>,
    },
    FileRead {
        path: TExpr,
        target: VarId,
    },
    FileWrite {
        content: VarId,
        path: TExpr,
        append: bool,
    },
    PathDelete {
        path: TExpr,
        is_dir: bool,
    },
    FileCopy {
        src: TExpr,
        dst: TExpr,
    },
    FileRename {
        old: TExpr,
        new: TExpr,
    },
    DirCreate {
        path: TExpr,
    },
    DirList {
        path: TExpr,
        target: VarId,
    },
    TextTransform {
        target: VarId,
        kind: TextTransformKind,
    },
    TextReplace {
        target: VarId,
        old: TExpr,
        new: TExpr,
    },
    TextSplit {
        target: VarId,
        sep: TExpr,
        result: VarId,
    },
    NowTime {
        kind: NowTimeKind,
        target: VarId,
    },
    TimeAdd {
        target: VarId,
        amount: TExpr,
        is_hours: bool,
        result: VarId,
    },
    DateDiff {
        t1: TExpr,
        t2: TExpr,
        result: VarId,
    },
    JsonParse {
        text: TExpr,
        target: VarId,
    },
    JsonStringify {
        json: VarId,
        target: VarId,
    },
    JsonSetField {
        target: VarId,
        key: TExpr,
        value: TExpr,
    },
    JsonPush {
        target: VarId,
        item: TExpr,
    },
    JsonRemove {
        target: VarId,
        key: TExpr,
    },
    HttpRequest {
        method: String,
        url: TExpr,
        body: Option<TExpr>,
        is_json: bool,
        target: VarId,
    },
    HttpRespField {
        resp: VarId,
        is_status: bool,
        target: VarId,
    },
    HttpServerNew,
    HttpRoute {
        method: String,
        path: String,
        handler_func_idx: u32,
    },
    HttpReply {
        status: Option<TExpr>,
        body: TExpr,
        is_json: bool,
    },
    HttpServe {
        port: TExpr,
        port_out: Option<VarId>,
    },
    HttpServerStop,
    WsConnect {
        url: TExpr,
        target: VarId,
    },
    WsSend {
        conn: VarId,
        msg: TExpr,
    },
    WsRecv {
        conn: VarId,
        target: VarId,
    },
    WsClose {
        conn: VarId,
    },
    DbConnect {
        path: TExpr,
        target: VarId,
    },
    DbExec {
        db: VarId,
        sql: TExpr,
        params: Option<TExpr>,
    },
    DbQuery {
        db: VarId,
        sql: TExpr,
        params: Option<TExpr>,
        target: VarId,
    },
    DbTx {
        db: VarId,
        op: DbTxOp,
    },
    DbClose {
        db: VarId,
    },
    GuiApp {
        name: Option<TExpr>,
        body: Vec<TStmt>,
    },
    GuiWindowProp {
        title: Option<TExpr>,
        width: Option<TExpr>,
        height: Option<TExpr>,
    },
    GuiAddWidget {
        kind: GuiWidgetKind,
        text: TExpr,
        hint: Option<TExpr>,
    },
    GuiOnClick {
        button: TExpr,
        handler_func_idx: u32,
    },
    GuiLifecycle {
        kind: GuiLifecycleKind,
        handler_func_idx: u32,
    },
    GuiMessage(TExpr),
    GuiRun,
    GameApp(Vec<TStmt>),
    GameWindowProp {
        title: Option<TExpr>,
        width: Option<TExpr>,
        height: Option<TExpr>,
    },
    GameEntity {
        name: String,
        x: Box<TExpr>,
        y: Box<TExpr>,
        w: Box<TExpr>,
        h: Box<TExpr>,
        color: Box<TExpr>,
    },
    GameLoop {
        handler_func_idx: u32,
    },
    GameClear(TExpr),
    GameDrawEntity(String),
    GameDrawText {
        text: TExpr,
        x: Option<TExpr>,
        y: Option<TExpr>,
    },
    GameMoveEntity {
        name: String,
        dir: GameDir,
        amount: TExpr,
    },
    GamePlaySound(TExpr),
    GameStart,
    GameStop,
    RecordFieldUpdate {
        target_var: VarId,
        path: Vec<(u32, u32, Ty)>,
        value: TExpr,
    },
}

#[derive(Clone, Debug)]
pub struct TFunc {
    pub symbol_name: String,
    pub param_count: usize,
    pub is_closure: bool,
    pub closure_env: Vec<Ty>,
    pub vars: Vec<VarInfo>,
    pub ret: Option<Ty>,
    pub body: Vec<TStmt>,
}

#[derive(Clone, Debug, Default)]
pub struct TProgram {
    pub vars: Vec<VarInfo>,
    pub stmts: Vec<TStmt>,
    pub funcs: Vec<TFunc>,
    pub records: Vec<RecordSchema>,
    pub enums: Vec<EnumSchema>,
}

pub struct CheckResult {
    pub program: TProgram,
    pub diagnostics: Vec<Diagnostic>,
}

impl CheckResult {
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.severity == kadir_diagnostics::Severity::Hata)
    }
}

#[derive(Clone)]
struct FuncDefInfo {
    global_key: String,
    owner_mod: usize,
    name: Ident,
    type_params: Vec<Ident>,
    params: Vec<kadir_syntax::ast::FuncParam>,
    body: Vec<Stmt>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct TypeTemplateId {
    pub module: String,
    pub decl_id: u32,
}

const MAX_TYPE_DEPTH: usize = 16;

#[derive(Clone, Default)]
struct ModuleScope {
    #[allow(dead_code)]
    canonical_id: String,
    _display_name: String,
    next_decl_id: u32,
    local_funcs: HashMap<String, String>,
    local_records: HashMap<String, u32>,
    local_enums: HashMap<String, u32>,
    local_generic_records: HashMap<String, usize>,
    local_generic_enums: HashMap<String, usize>,
    exported_funcs: HashMap<String, String>,
    exported_records: HashMap<String, u32>,
    exported_enums: HashMap<String, u32>,
    imported: HashMap<String, usize>,
}

#[derive(Clone)]
enum InstState {
    Checking(Option<Ty>),
    Done(Option<Ty>),
}

#[derive(Clone, Debug)]
enum GenericTypeRef {
    Concrete(Ty),
    Param(usize),
    List(Box<GenericTypeRef>),
    Dict(Box<GenericTypeRef>, Box<GenericTypeRef>),
    Func {
        params: Vec<GenericTypeRef>,
        ret: Option<Box<GenericTypeRef>>,
    },
    AppliedEnum {
        tmpl_idx: usize,
        args: Vec<GenericTypeRef>,
        span: Span,
    },
    AppliedRecord {
        tmpl_idx: usize,
        args: Vec<GenericTypeRef>,
        span: Span,
    },
}

#[derive(Clone, Debug)]
struct GenericRecordTemplate {
    tmpl_id: TypeTemplateId,
    name: String,
    #[allow(dead_code)]
    key: String,
    param_count: usize,
    fields: Vec<(String, String, GenericTypeRef)>,
}

#[derive(Clone, Debug)]
struct GenericVariantTemplate {
    name: String,
    key: String,
    tag: u16,
    fields: Vec<(String, String, GenericTypeRef)>,
}

#[derive(Clone, Debug)]
struct GenericEnumTemplate {
    tmpl_id: TypeTemplateId,
    name: String,
    key: String,
    param_count: usize,
    variants: Vec<GenericVariantTemplate>,
}

fn builtin_generic_enums() -> Vec<GenericEnumTemplate> {
    vec![
        GenericEnumTemplate {
            tmpl_id: TypeTemplateId {
                module: "__builtin__".to_string(),
                decl_id: 0,
            },
            name: "Seçenek".to_string(),
            key: morph::ident_key("Seçenek"),
            param_count: 1,
            variants: vec![
                GenericVariantTemplate {
                    name: "Var".to_string(),
                    key: morph::ident_key("Var"),
                    tag: 0,
                    fields: vec![(
                        "değer".to_string(),
                        morph::ident_key("değer"),
                        GenericTypeRef::Param(0),
                    )],
                },
                GenericVariantTemplate {
                    name: "Yok".to_string(),
                    key: "yok".to_string(),
                    tag: 1,
                    fields: vec![],
                },
            ],
        },
        GenericEnumTemplate {
            tmpl_id: TypeTemplateId {
                module: "__builtin__".to_string(),
                decl_id: 1,
            },
            name: "Sonuç".to_string(),
            key: morph::ident_key("Sonuç"),
            param_count: 2,
            variants: vec![
                GenericVariantTemplate {
                    name: "Başarılı".to_string(),
                    key: morph::ident_key("Başarılı"),
                    tag: 0,
                    fields: vec![(
                        "değer".to_string(),
                        morph::ident_key("değer"),
                        GenericTypeRef::Param(0),
                    )],
                },
                GenericVariantTemplate {
                    name: "Başarısız".to_string(),
                    key: morph::ident_key("Başarısız"),
                    tag: 1,
                    fields: vec![(
                        "hata".to_string(),
                        morph::ident_key("hata"),
                        GenericTypeRef::Param(1),
                    )],
                },
            ],
        },
    ]
}

struct FuncRegistry {
    defs: HashMap<String, FuncDefInfo>,
    instances: HashMap<(String, Vec<Ty>), usize>,
    states: Vec<InstState>,
    funcs: Vec<Option<TFunc>>,
    records: Vec<RecordSchema>,
    enums: Vec<EnumSchema>,
    generic_records: Vec<GenericRecordTemplate>,
    generic_enums: Vec<GenericEnumTemplate>,
    mono_records: HashMap<(TypeTemplateId, Vec<Ty>), u32>,
    mono_enums: HashMap<(TypeTemplateId, Vec<Ty>), u32>,
    mono_reverse: HashMap<u32, TypeTemplateId>,
    record_depths: HashMap<u32, usize>,
    enum_depths: HashMap<u32, usize>,
    active_type_insts: Vec<(TypeTemplateId, Vec<usize>)>,
    active_func_insts: Vec<(String, Vec<usize>)>,
    mod_scopes: Vec<ModuleScope>,
}

impl FuncRegistry {
    fn ty_depth(&self, ty: &Ty) -> usize {
        match ty {
            Ty::Liste(ic) => 1 + self.ty_depth(ic),
            Ty::Sozluk(k, v) => 1 + self.ty_depth(k).max(self.ty_depth(v)),
            Ty::Is { params, ret } => {
                1 + params
                    .iter()
                    .map(|p| self.ty_depth(p))
                    .chain(ret.as_deref().map(|r| self.ty_depth(r)))
                    .max()
                    .unwrap_or(0)
            }
            Ty::Kayit(rid) => self.record_depths.get(rid).copied().unwrap_or(1),
            Ty::Enum(eid) => self.enum_depths.get(eid).copied().unwrap_or(1),
            _ => 1,
        }
    }

    fn find_generic_enum_in(&self, unit_idx: usize, key: &str) -> Option<usize> {
        if let Some(ms) = self.mod_scopes.get(unit_idx)
            && let Some(&idx) = ms.local_generic_enums.get(key)
        {
            return Some(idx);
        }
        // Yerleşik generic enumlar (Seçenek, Sonuç) her modülde görünür
        self.generic_enums.iter().take(2).position(|g| g.key == key)
    }

    fn find_generic_record_in(&self, unit_idx: usize, key: &str) -> Option<usize> {
        self.mod_scopes
            .get(unit_idx)
            .and_then(|ms| ms.local_generic_records.get(key).copied())
    }

    fn eval_generic_type_ref(
        &mut self,
        gref: &GenericTypeRef,
        args: &[Ty],
        diags: &mut Vec<Diagnostic>,
    ) -> Option<Ty> {
        match gref {
            GenericTypeRef::Concrete(t) => Some(t.clone()),
            GenericTypeRef::Param(idx) => args.get(*idx).cloned(),
            GenericTypeRef::List(ic) => {
                let inner = self.eval_generic_type_ref(ic, args, diags)?;
                Some(Ty::Liste(Box::new(inner)))
            }
            GenericTypeRef::Dict(k, v) => {
                let kt = self.eval_generic_type_ref(k, args, diags)?;
                let vt = self.eval_generic_type_ref(v, args, diags)?;
                Some(Ty::Sozluk(Box::new(kt), Box::new(vt)))
            }
            GenericTypeRef::Func { params, ret } => {
                let mut ps = Vec::with_capacity(params.len());
                for p in params {
                    ps.push(self.eval_generic_type_ref(p, args, diags)?);
                }
                let r = match ret {
                    Some(rt) => Some(Box::new(self.eval_generic_type_ref(rt, args, diags)?)),
                    None => None,
                };
                Some(Ty::Is { params: ps, ret: r })
            }
            GenericTypeRef::AppliedEnum {
                tmpl_idx,
                args: sub_args,
                span,
            } => {
                let mut concrete_sub = Vec::with_capacity(sub_args.len());
                for sa in sub_args {
                    concrete_sub.push(self.eval_generic_type_ref(sa, args, diags)?);
                }
                let eid = self.instantiate_generic_enum(*tmpl_idx, concrete_sub, *span, diags)?;
                Some(Ty::Enum(eid))
            }
            GenericTypeRef::AppliedRecord {
                tmpl_idx,
                args: sub_args,
                span,
            } => {
                let mut concrete_sub = Vec::with_capacity(sub_args.len());
                for sa in sub_args {
                    concrete_sub.push(self.eval_generic_type_ref(sa, args, diags)?);
                }
                let rid = self.instantiate_generic_record(*tmpl_idx, concrete_sub, *span, diags)?;
                Some(Ty::Kayit(rid))
            }
        }
    }

    fn instantiate_generic_record(
        &mut self,
        tmpl_idx: usize,
        args: Vec<Ty>,
        span: Span,
        diags: &mut Vec<Diagnostic>,
    ) -> Option<u32> {
        let tmpl = self.generic_records[tmpl_idx].clone();
        let key = (tmpl.tmpl_id.clone(), args.clone());
        if let Some(&rid) = self.mono_records.get(&key) {
            return Some(rid);
        }
        let arg_depths: Vec<usize> = args.iter().map(|a| self.ty_depth(a)).collect();
        let max_arg_depth = arg_depths.iter().copied().max().unwrap_or(0);
        if max_arg_depth >= MAX_TYPE_DEPTH {
            diags.push(err(
                "K0348",
                span,
                format!(
                    "`{}` türü için iç içelik derinliği sınırı ({MAX_TYPE_DEPTH}) aşıldı; sonsuz tür büyümesi engellendi.",
                    tmpl.name
                ),
            ));
            return None;
        }
        for (active_id, prev_depths) in &self.active_type_insts {
            if *active_id == tmpl.tmpl_id
                && arg_depths
                    .iter()
                    .zip(prev_depths.iter())
                    .any(|(d, pd)| d > pd)
            {
                diags.push(err(
                    "K0355",
                    span,
                    format!(
                        "`{}` türü kendi içinde sürekli büyüyen tür argümanı ile özyinelemeli tanımlanamaz.",
                        tmpl.name
                    ),
                ));
                return None;
            }
        }

        let args_str: Vec<String> = args.iter().map(|t| t.ad()).collect();
        let concrete_name = format!("{}[{}]", tmpl.name, args_str.join(", "));
        let rid = self.records.len() as u32;
        self.records.push(RecordSchema {
            id: rid,
            name: concrete_name.clone(),
            key: morph::ident_key(&concrete_name),
            fields: Vec::new(),
        });
        self.mono_records.insert(key, rid);
        self.record_depths.insert(rid, 1 + max_arg_depth);
        self.active_type_insts
            .push((tmpl.tmpl_id.clone(), arg_depths));

        let mut resolved_fields = Vec::with_capacity(tmpl.fields.len());
        let mut ok = true;
        for (fname, fkey, gref) in &tmpl.fields {
            let Some(ty) = self.eval_generic_type_ref(gref, &args, diags) else {
                ok = false;
                break;
            };
            resolved_fields.push(RecordFieldSchema {
                name: fname.clone(),
                key: fkey.clone(),
                ty,
            });
        }
        self.active_type_insts.pop();
        if !ok {
            return None;
        }
        self.records[rid as usize].fields = resolved_fields;
        Some(rid)
    }

    fn instantiate_generic_enum(
        &mut self,
        tmpl_idx: usize,
        args: Vec<Ty>,
        span: Span,
        diags: &mut Vec<Diagnostic>,
    ) -> Option<u32> {
        let tmpl = self.generic_enums[tmpl_idx].clone();
        let key = (tmpl.tmpl_id.clone(), args.clone());
        if let Some(&eid) = self.mono_enums.get(&key) {
            return Some(eid);
        }
        let arg_depths: Vec<usize> = args.iter().map(|a| self.ty_depth(a)).collect();
        let max_arg_depth = arg_depths.iter().copied().max().unwrap_or(0);
        if max_arg_depth >= MAX_TYPE_DEPTH {
            diags.push(err(
                "K0348",
                span,
                format!(
                    "`{}` durumu için iç içelik derinliği sınırı ({MAX_TYPE_DEPTH}) aşıldı; sonsuz tür büyümesi engellendi.",
                    tmpl.name
                ),
            ));
            return None;
        }
        for (active_id, prev_depths) in &self.active_type_insts {
            if *active_id == tmpl.tmpl_id
                && arg_depths
                    .iter()
                    .zip(prev_depths.iter())
                    .any(|(d, pd)| d > pd)
            {
                diags.push(err(
                    "K0355",
                    span,
                    format!(
                        "`{}` durumu kendi içinde sürekli büyüyen tür argümanı ile özyinelemeli tanımlanamaz.",
                        tmpl.name
                    ),
                ));
                return None;
            }
        }

        let args_str: Vec<String> = args.iter().map(|t| t.ad()).collect();
        let concrete_name = format!("{}[{}]", tmpl.name, args_str.join(", "));
        let eid = self.enums.len() as u32;
        self.enums.push(EnumSchema {
            id: eid,
            name: concrete_name.clone(),
            key: morph::ident_key(&concrete_name),
            variants: Vec::new(),
        });
        self.mono_enums.insert(key, eid);
        self.mono_reverse.insert(eid, tmpl.tmpl_id.clone());
        self.enum_depths.insert(eid, 1 + max_arg_depth);
        self.active_type_insts
            .push((tmpl.tmpl_id.clone(), arg_depths));

        let mut resolved_variants = Vec::with_capacity(tmpl.variants.len());
        let mut ok = true;
        for v in &tmpl.variants {
            let mut vfields = Vec::with_capacity(v.fields.len());
            for (fname, fkey, gref) in &v.fields {
                let Some(ty) = self.eval_generic_type_ref(gref, &args, diags) else {
                    ok = false;
                    break;
                };
                vfields.push(RecordFieldSchema {
                    name: fname.clone(),
                    key: fkey.clone(),
                    ty,
                });
            }
            if !ok {
                break;
            }
            resolved_variants.push(EnumVariantSchema {
                tag: v.tag,
                name: v.name.clone(),
                key: v.key.clone(),
                fields: vfields,
            });
        }
        self.active_type_insts.pop();
        if !ok {
            return None;
        }
        self.enums[eid as usize].variants = resolved_variants;
        Some(eid)
    }
}

pub fn check(program: &Program, sm: &SourceMap) -> CheckResult {
    check_with_modules(program, &[], sm)
}

pub fn check_with_modules(
    program: &Program,
    modules: &[ImportedModule],
    sm: &SourceMap,
) -> CheckResult {
    check_with_module_graph(program, modules, &HashMap::new(), sm)
}

pub fn check_with_module_graph(
    program: &Program,
    modules: &[ImportedModule],
    root_visible_imports: &HashMap<String, String>,
    sm: &SourceMap,
) -> CheckResult {
    let mut reg = FuncRegistry {
        defs: HashMap::new(),
        instances: HashMap::new(),
        states: Vec::new(),
        funcs: Vec::new(),
        records: Vec::new(),
        enums: Vec::new(),
        generic_records: Vec::new(),
        generic_enums: builtin_generic_enums(),
        mono_records: HashMap::new(),
        mono_enums: HashMap::new(),
        mono_reverse: HashMap::new(),
        record_depths: HashMap::new(),
        enum_depths: HashMap::new(),
        active_type_insts: Vec::new(),
        active_func_insts: Vec::new(),
        mod_scopes: Vec::with_capacity(modules.len() + 1),
    };
    let mut diags = Vec::new();
    let total_units = modules.len() + 1;
    let mut mod_alias_to_idx: HashMap<String, usize> = HashMap::new();
    let mut unit_id_to_idx: HashMap<String, usize> = HashMap::new();
    for (idx, m) in modules.iter().enumerate() {
        mod_alias_to_idx.insert(m.alias_key.clone(), idx);
        if !m.unit_id.is_empty() {
            unit_id_to_idx.insert(m.unit_id.clone(), idx);
        }
    }

    struct RawRecDef {
        name: Ident,
        fields: Vec<RecordFieldDef>,
        global_id: u32,
        unit_idx: usize,
    }
    struct RawGenericRecDef {
        name: Ident,
        type_params: Vec<Ident>,
        fields: Vec<RecordFieldDef>,
        tmpl_idx: usize,
        unit_idx: usize,
    }
    struct RawEnumDef {
        name: Ident,
        variants: Vec<kadir_syntax::ast::EnumVariantDef>,
        global_id: u32,
        unit_idx: usize,
    }
    struct RawGenericEnumDef {
        name: Ident,
        type_params: Vec<Ident>,
        variants: Vec<kadir_syntax::ast::EnumVariantDef>,
        tmpl_idx: usize,
        unit_idx: usize,
    }
    let mut all_top_stmts: Vec<Vec<Stmt>> = vec![Vec::new(); total_units];
    let mut raw_records: Vec<RawRecDef> = Vec::new();
    let mut raw_generic_records: Vec<RawGenericRecDef> = Vec::new();
    let mut raw_enums: Vec<RawEnumDef> = Vec::new();
    let mut raw_generic_enums: Vec<RawGenericEnumDef> = Vec::new();

    for unit_idx in 0..total_units {
        let (unit_prog, display_name, canonical_id) = if unit_idx < modules.len() {
            let cid = if !modules[unit_idx].unit_id.is_empty() {
                modules[unit_idx].unit_id.clone()
            } else {
                format!("mod:{}", modules[unit_idx].alias_key)
            };
            (
                &modules[unit_idx].program,
                modules[unit_idx].display_name.clone(),
                cid,
            )
        } else {
            (program, "<ana>".to_string(), "__main__".to_string())
        };
        let mut ms = ModuleScope {
            canonical_id: canonical_id.clone(),
            _display_name: display_name,
            ..Default::default()
        };
        let mut pending_exports: Vec<(ExportKind, Ident)> = Vec::new();

        for s in &unit_prog.stmts {
            match &s.kind {
                StmtKind::ModuleUse { path: _, name, .. } => {
                    let visible_map = if unit_idx < modules.len() {
                        &modules[unit_idx].visible_imports
                    } else {
                        root_visible_imports
                    };
                    let resolved_target = if !visible_map.is_empty() {
                        visible_map
                            .get(&name.key)
                            .and_then(|uid| unit_id_to_idx.get(uid).copied())
                    } else {
                        mod_alias_to_idx.get(&name.key).copied()
                    };
                    if ms.imported.contains_key(&name.key) {
                        diags.push(err(
                            "K0360",
                            name.span,
                            format!("`{}` kütüphanesi bu dosyada zaten kullanılmış.", name.text),
                        ));
                    } else if let Some(target_idx) = resolved_target {
                        ms.imported.insert(name.key.clone(), target_idx);
                    } else {
                        diags.push(err(
                            "K0361",
                            name.span,
                            format!("`{}` kütüphanesi bulunamadı.", name.text),
                        ));
                    }
                }
                StmtKind::FuncDef {
                    name,
                    type_params,
                    params,
                    body,
                } => {
                    if ms.local_funcs.contains_key(&name.key) {
                        diags.push(err(
                            "K0340",
                            name.span,
                            format!("`{}` adında bir iş zaten tanımlanmış.", name.text),
                        ));
                    } else {
                        let global_key = format!("__m{unit_idx}__{}", name.key);
                        ms.local_funcs.insert(name.key.clone(), global_key.clone());
                        reg.defs.insert(
                            global_key.clone(),
                            FuncDefInfo {
                                global_key,
                                owner_mod: unit_idx,
                                name: name.clone(),
                                type_params: type_params.clone(),
                                params: params.clone(),
                                body: body.clone(),
                            },
                        );
                    }
                }
                StmtKind::RecordDef {
                    name,
                    type_params,
                    fields,
                } => {
                    if ms.local_records.contains_key(&name.key)
                        || ms.local_enums.contains_key(&name.key)
                        || ms.local_generic_records.contains_key(&name.key)
                        || ms.local_generic_enums.contains_key(&name.key)
                    {
                        diags.push(err(
                            "K0350",
                            name.span,
                            format!("`{}` adında bir tür zaten tanımlanmış.", name.text),
                        ));
                    } else if type_params.is_empty() {
                        let global_id = reg.records.len() as u32;
                        ms.local_records.insert(name.key.clone(), global_id);
                        reg.records.push(RecordSchema {
                            id: global_id,
                            name: name.text.clone(),
                            key: name.key.clone(),
                            fields: Vec::new(),
                        });
                        raw_records.push(RawRecDef {
                            name: name.clone(),
                            fields: fields.clone(),
                            global_id,
                            unit_idx,
                        });
                    } else {
                        let decl_id = ms.next_decl_id;
                        ms.next_decl_id += 1;
                        let tmpl_idx = reg.generic_records.len();
                        ms.local_generic_records.insert(name.key.clone(), tmpl_idx);
                        reg.generic_records.push(GenericRecordTemplate {
                            tmpl_id: TypeTemplateId {
                                module: canonical_id.clone(),
                                decl_id,
                            },
                            name: name.text.clone(),
                            key: name.key.clone(),
                            param_count: type_params.len(),
                            fields: Vec::new(),
                        });
                        raw_generic_records.push(RawGenericRecDef {
                            name: name.clone(),
                            type_params: type_params.clone(),
                            fields: fields.clone(),
                            tmpl_idx,
                            unit_idx,
                        });
                    }
                }
                StmtKind::EnumDef {
                    name,
                    type_params,
                    variants,
                } => {
                    if ms.local_records.contains_key(&name.key)
                        || ms.local_enums.contains_key(&name.key)
                        || ms.local_generic_records.contains_key(&name.key)
                        || ms.local_generic_enums.contains_key(&name.key)
                    {
                        diags.push(err(
                            "K0350",
                            name.span,
                            format!(
                                "`{}` adında bir tür veya durum zaten tanımlanmış.",
                                name.text
                            ),
                        ));
                    } else if type_params.is_empty() {
                        let global_id = reg.enums.len() as u32;
                        ms.local_enums.insert(name.key.clone(), global_id);
                        reg.enums.push(EnumSchema {
                            id: global_id,
                            name: name.text.clone(),
                            key: name.key.clone(),
                            variants: Vec::new(),
                        });
                        raw_enums.push(RawEnumDef {
                            name: name.clone(),
                            variants: variants.clone(),
                            global_id,
                            unit_idx,
                        });
                    } else {
                        let decl_id = ms.next_decl_id;
                        ms.next_decl_id += 1;
                        let tmpl_idx = reg.generic_enums.len();
                        ms.local_generic_enums.insert(name.key.clone(), tmpl_idx);
                        reg.generic_enums.push(GenericEnumTemplate {
                            tmpl_id: TypeTemplateId {
                                module: canonical_id.clone(),
                                decl_id,
                            },
                            name: name.text.clone(),
                            key: name.key.clone(),
                            param_count: type_params.len(),
                            variants: Vec::new(),
                        });
                        raw_generic_enums.push(RawGenericEnumDef {
                            name: name.clone(),
                            type_params: type_params.clone(),
                            variants: variants.clone(),
                            tmpl_idx,
                            unit_idx,
                        });
                    }
                }
                StmtKind::Export { kind, name } => {
                    pending_exports.push((*kind, name.clone()));
                }
                _ => all_top_stmts[unit_idx].push(s.clone()),
            }
        }

        for (kind, name) in pending_exports {
            match kind {
                ExportKind::Func => {
                    if let Some(gk) = ms.local_funcs.get(&name.key) {
                        ms.exported_funcs.insert(name.key.clone(), gk.clone());
                    } else {
                        diags.push(err(
                            "K0362",
                            name.span,
                            format!(
                                "Dışarıya açılmak istenen `{}` işi bu dosyada tanımlı değil.",
                                name.text
                            ),
                        ));
                    }
                }
                ExportKind::Record => {
                    if let Some(&rid) = ms.local_records.get(&name.key) {
                        ms.exported_records.insert(name.key.clone(), rid);
                    } else if let Some(&eid) = ms.local_enums.get(&name.key) {
                        ms.exported_enums.insert(name.key.clone(), eid);
                    } else {
                        diags.push(err(
                            "K0363",
                            name.span,
                            format!(
                                "Dışarıya açılmak istenen `{}` türü bu dosyada tanımlı değil.",
                                name.text
                            ),
                        ));
                    }
                }
            }
        }
        reg.mod_scopes.push(ms);
    }

    // Genel (parametrik) kayıt şablonlarının alan türlerini çözümle
    for rgr in &raw_generic_records {
        let param_map: HashMap<String, usize> = rgr
            .type_params
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.clone(), i))
            .collect();
        let mut seen_fields: HashMap<String, Span> = HashMap::new();
        let mut resolved_fields = Vec::with_capacity(rgr.fields.len());
        for f in &rgr.fields {
            if seen_fields.contains_key(&f.name.key) {
                diags.push(err(
                    "K0351",
                    f.name.span,
                    format!(
                        "`{}` türünde `{}` alanı birden fazla kez tanımlanmış.",
                        rgr.name.text, f.name.text
                    ),
                ));
                continue;
            }
            seen_fields.insert(f.name.key.clone(), f.name.span);
            if let Some(gref) = resolve_generic_type_expr(
                &f.ty,
                rgr.unit_idx,
                &param_map,
                &mut reg,
                f.span,
                &mut diags,
            ) {
                resolved_fields.push((f.name.text.clone(), f.name.key.clone(), gref));
            }
        }
        reg.generic_records[rgr.tmpl_idx].fields = resolved_fields;
    }

    // Genel (parametrik) enum şablonlarının varyant ve alan türlerini çözümle
    for rge in &raw_generic_enums {
        let param_map: HashMap<String, usize> = rge
            .type_params
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.clone(), i))
            .collect();
        let mut seen_vars: HashMap<String, Span> = HashMap::new();
        let mut resolved_variants = Vec::with_capacity(rge.variants.len());
        for v in &rge.variants {
            if seen_vars.contains_key(&v.name.key) {
                diags.push(err(
                    "K0371",
                    v.name.span,
                    format!(
                        "`{}` durumunda `{}` seçeneği birden fazla kez tanımlanmış.",
                        rge.name.text, v.name.text
                    ),
                ));
                continue;
            }
            seen_vars.insert(v.name.key.clone(), v.name.span);
            let mut seen_fields: HashMap<String, Span> = HashMap::new();
            let mut resolved_fields = Vec::with_capacity(v.fields.len());
            for f in &v.fields {
                if seen_fields.contains_key(&f.name.key) {
                    diags.push(err(
                        "K0351",
                        f.name.span,
                        format!(
                            "`{}::{}` durumunda `{}` alanı birden fazla kez tanımlanmış.",
                            rge.name.text, v.name.text, f.name.text
                        ),
                    ));
                    continue;
                }
                seen_fields.insert(f.name.key.clone(), f.name.span);
                if let Some(gref) = resolve_generic_type_expr(
                    &f.ty,
                    rge.unit_idx,
                    &param_map,
                    &mut reg,
                    f.span,
                    &mut diags,
                ) {
                    resolved_fields.push((f.name.text.clone(), f.name.key.clone(), gref));
                }
            }
            let tag = resolved_variants.len() as u16;
            resolved_variants.push(GenericVariantTemplate {
                name: v.name.text.clone(),
                key: v.name.key.clone(),
                tag,
                fields: resolved_fields,
            });
        }
        reg.generic_enums[rge.tmpl_idx].variants = resolved_variants;
    }

    // Alan türlerini çözümle ve yinelenen alan adlarını denetle
    for rr in &raw_records {
        let mut seen_fields: HashMap<String, Span> = HashMap::new();
        let mut resolved_fields = Vec::with_capacity(rr.fields.len());
        for f in &rr.fields {
            if seen_fields.contains_key(&f.name.key) {
                diags.push(err(
                    "K0351",
                    f.name.span,
                    format!(
                        "`{}` türünde `{}` alanı birden fazla kez tanımlanmış.",
                        rr.name.text, f.name.text
                    ),
                ));
                continue;
            }
            seen_fields.insert(f.name.key.clone(), f.name.span);
            let ty = resolve_type_expr(&f.ty, rr.unit_idx, &mut reg, f.span, &mut diags);
            resolved_fields.push(RecordFieldSchema {
                name: f.name.text.clone(),
                key: f.name.key.clone(),
                ty,
            });
        }
        reg.records[rr.global_id as usize].fields = resolved_fields;
    }

    // Durum (enum) varyant ve alan türlerini çözümle
    for re in &raw_enums {
        let mut seen_vars: HashMap<String, Span> = HashMap::new();
        let mut resolved_variants = Vec::with_capacity(re.variants.len());
        for v in &re.variants {
            if seen_vars.contains_key(&v.name.key) {
                diags.push(err(
                    "K0371",
                    v.name.span,
                    format!(
                        "`{}` durumunda `{}` seçeneği birden fazla kez tanımlanmış.",
                        re.name.text, v.name.text
                    ),
                ));
                continue;
            }
            seen_vars.insert(v.name.key.clone(), v.name.span);
            let mut seen_fields: HashMap<String, Span> = HashMap::new();
            let mut resolved_fields = Vec::with_capacity(v.fields.len());
            for f in &v.fields {
                if seen_fields.contains_key(&f.name.key) {
                    diags.push(err(
                        "K0351",
                        f.name.span,
                        format!(
                            "`{}::{}` durumunda `{}` alanı birden fazla kez tanımlanmış.",
                            re.name.text, v.name.text, f.name.text
                        ),
                    ));
                    continue;
                }
                seen_fields.insert(f.name.key.clone(), f.name.span);
                let ty = resolve_type_expr(&f.ty, re.unit_idx, &mut reg, f.span, &mut diags);
                resolved_fields.push(RecordFieldSchema {
                    name: f.name.text.clone(),
                    key: f.name.key.clone(),
                    ty,
                });
            }
            let tag = resolved_variants.len() as u16;
            resolved_variants.push(EnumVariantSchema {
                tag,
                name: v.name.text.clone(),
                key: v.name.key.clone(),
                fields: resolved_fields,
            });
        }
        reg.enums[re.global_id as usize].variants = resolved_variants;
    }

    // Doğrudan veya dolaylı sonsuz boyutlu kayıt döngüsü denetimi (A -> B -> A)
    for rr in &raw_records {
        let mut visiting = vec![rr.global_id];
        if has_direct_record_cycle(rr.global_id, &reg.records, &mut visiting) {
            diags.push(terr(
                "K0352",
                rr.name.span,
                format!(
                    "`{}` türü doğrudan veya dolaylı olarak kendisini alan olarak içeremez; sonsuz boyutlu tür oluşur.",
                    rr.name.text
                ),
            ));
        }
    }

    let mut c = Checker {
        sm,
        reg: &mut reg,
        cur_mod: 0,
        vars: Vec::new(),
        scopes: vec![HashMap::new()],
        dead: HashMap::new(),
        loop_depth: 0,
        in_func_idx: None,
        in_http_route: false,
        cur_ret: None,
        seen_void_ret: false,
        enclosing_visible: HashMap::new(),
        capture_by_key: HashMap::new(),
        captures_out: Vec::new(),
        capture_env_tys: Vec::new(),
        materialized_captures: HashMap::new(),
        materialized_inits: Vec::new(),
        type_env: HashMap::new(),
        diags,
    };
    let mut all_stmts = Vec::new();
    for (unit_idx, unit_stmts) in all_top_stmts.iter().enumerate() {
        c.cur_mod = unit_idx;
        c.scopes = vec![HashMap::new()];
        c.dead.clear();
        let stmts = c.block_stmts(unit_stmts, false);
        all_stmts.extend(stmts);
    }
    for (i, v) in c.vars.iter().enumerate() {
        if has_unknown(&v.ty) {
            let span = c
                .scopes
                .first()
                .and_then(|s| {
                    s.values()
                        .find(|b| b.id.0 as usize == i)
                        .map(|b| b.def_span)
                })
                .unwrap_or_default();
            c.diags.push(terr(
                "K0325",
                span,
                format!(
                    "`{}` listesine/sözlüğüne hiç eleman eklemediğin için türünü anlayamadım.",
                    v.name
                ),
            ));
        }
    }
    let final_vars = c.vars;
    let final_diags = c.diags;
    let funcs = reg.funcs.into_iter().flatten().collect();
    let records = reg.records;
    let enums = reg.enums;
    CheckResult {
        program: TProgram {
            vars: final_vars,
            stmts: all_stmts,
            funcs,
            records,
            enums,
        },
        diagnostics: final_diags,
    }
}

fn has_direct_record_cycle(cur: u32, records: &[RecordSchema], visiting: &mut Vec<u32>) -> bool {
    let Some(schema) = records.get(cur as usize) else {
        return false;
    };
    for f in &schema.fields {
        if let Ty::Kayit(next_id) = f.ty {
            if visiting.contains(&next_id) {
                return true;
            }
            visiting.push(next_id);
            let cyc = has_direct_record_cycle(next_id, records, visiting);
            visiting.pop();
            if cyc {
                return true;
            }
        }
    }
    false
}

fn resolve_record_ref(
    module: Option<&Ident>,
    name: &Ident,
    unit_idx: usize,
    mod_scopes: &[ModuleScope],
    diags: &mut Vec<Diagnostic>,
) -> Option<u32> {
    let ms = &mod_scopes[unit_idx];
    if let Some(m_id) = module {
        let Some(&target_idx) = ms.imported.get(&m_id.key) else {
            diags.push(err(
                "K0361",
                m_id.span,
                format!("`{}` kütüphanesi bu dosyada kullanılmamış.", m_id.text),
            ));
            return None;
        };
        let target_ms = &mod_scopes[target_idx];
        if let Some(&rid) = target_ms.exported_records.get(&name.key) {
            Some(rid)
        } else if target_ms.local_records.contains_key(&name.key) {
            diags.push(err(
                "K0364",
                name.span,
                format!(
                    "`{}` kütüphanesindeki `{}` türü dışarıya açılmamış.",
                    m_id.text, name.text
                ),
            ));
            None
        } else {
            diags.push(err(
                "K0353",
                name.span,
                format!(
                    "`{}` kütüphanesinde `{}` adında bir tür yok.",
                    m_id.text, name.text
                ),
            ));
            None
        }
    } else if let Some(&rid) = ms.local_records.get(&name.key) {
        Some(rid)
    } else {
        diags.push(err(
            "K0353",
            name.span,
            format!("`{}` adında tanımlı bir tür yok.", name.text),
        ));
        None
    }
}

fn resolve_generic_type_expr(
    te: &TypeExpr,
    unit_idx: usize,
    param_map: &HashMap<String, usize>,
    reg: &mut FuncRegistry,
    span: Span,
    diags: &mut Vec<Diagnostic>,
) -> Option<GenericTypeRef> {
    match te {
        TypeExpr::Tam => Some(GenericTypeRef::Concrete(Ty::Tam)),
        TypeExpr::Ondalik => Some(GenericTypeRef::Concrete(Ty::Ondalik)),
        TypeExpr::Metin => Some(GenericTypeRef::Concrete(Ty::Metin)),
        TypeExpr::Mantik => Some(GenericTypeRef::Concrete(Ty::Mantik)),
        TypeExpr::Liste(ic) => Some(GenericTypeRef::List(Box::new(resolve_generic_type_expr(
            ic, unit_idx, param_map, reg, span, diags,
        )?))),
        TypeExpr::Sozluk(k, v) => Some(GenericTypeRef::Dict(
            Box::new(resolve_generic_type_expr(
                k, unit_idx, param_map, reg, span, diags,
            )?),
            Box::new(resolve_generic_type_expr(
                v, unit_idx, param_map, reg, span, diags,
            )?),
        )),
        TypeExpr::Func { params, ret } => {
            let mut ps = Vec::with_capacity(params.len());
            for p in params {
                ps.push(resolve_generic_type_expr(
                    p, unit_idx, param_map, reg, span, diags,
                )?);
            }
            let r = match ret {
                Some(rt) => Some(Box::new(resolve_generic_type_expr(
                    rt, unit_idx, param_map, reg, span, diags,
                )?)),
                None => None,
            };
            Some(GenericTypeRef::Func { params: ps, ret: r })
        }
        TypeExpr::Kayit { module, name } => {
            if module.is_none()
                && let Some(&pidx) = param_map.get(&name.key)
            {
                return Some(GenericTypeRef::Param(pidx));
            }
            if module.is_none() {
                if let Some(tmpl_idx) = reg.find_generic_enum_in(unit_idx, &name.key) {
                    let expected_n = reg.generic_enums[tmpl_idx].param_count;
                    let tname = reg.generic_enums[tmpl_idx].name.clone();
                    diags.push(err(
                        "K0388",
                        name.span,
                        format!(
                            "`{tname}` genel bir türdür; {expected_n} tür argümanı belirtmelisin."
                        ),
                    ));
                    return None;
                }
                if let Some(tmpl_idx) = reg.find_generic_record_in(unit_idx, &name.key) {
                    let expected_n = reg.generic_records[tmpl_idx].param_count;
                    let tname = reg.generic_records[tmpl_idx].name.clone();
                    diags.push(err(
                        "K0388",
                        name.span,
                        format!(
                            "`{tname}` genel bir türdür; {expected_n} tür argümanı belirtmelisin."
                        ),
                    ));
                    return None;
                }
            }
            let ty = resolve_type_expr(te, unit_idx, reg, span, diags);
            if ty == Ty::Hata {
                None
            } else {
                Some(GenericTypeRef::Concrete(ty))
            }
        }
        TypeExpr::Applied { module, name, args } => {
            if module.is_some() {
                diags.push(err(
                    "K0388",
                    name.span,
                    "Genel türler 12F-A aşamasında kütüphane ön eki olmadan kullanılır.",
                ));
                return None;
            }
            if name.key == "liste" {
                if args.len() != 1 {
                    diags.push(err(
                        "K0388",
                        name.span,
                        "`Liste` türü 1 tür parametresi bekliyor.",
                    ));
                    return None;
                }
                let inner =
                    resolve_generic_type_expr(&args[0], unit_idx, param_map, reg, span, diags)?;
                return Some(GenericTypeRef::List(Box::new(inner)));
            }
            if name.key == "sözlük" || name.key == "sozluk" {
                if args.len() != 2 {
                    diags.push(err(
                        "K0388",
                        name.span,
                        "`Sözlük` türü 2 tür parametresi bekliyor.",
                    ));
                    return None;
                }
                let k = resolve_generic_type_expr(&args[0], unit_idx, param_map, reg, span, diags)?;
                let v = resolve_generic_type_expr(&args[1], unit_idx, param_map, reg, span, diags)?;
                return Some(GenericTypeRef::Dict(Box::new(k), Box::new(v)));
            }
            if let Some(tmpl_idx) = reg.find_generic_enum_in(unit_idx, &name.key) {
                let expected_n = reg.generic_enums[tmpl_idx].param_count;
                if args.len() != expected_n {
                    let tname = reg.generic_enums[tmpl_idx].name.clone();
                    diags.push(err(
                        "K0388",
                        name.span,
                        format!(
                            "`{tname}` türü {expected_n} tür parametresi bekliyor ama {} tane verdin.",
                            args.len()
                        ),
                    ));
                    return None;
                }
                let mut g_args = Vec::with_capacity(args.len());
                for a in args {
                    g_args.push(resolve_generic_type_expr(
                        a, unit_idx, param_map, reg, span, diags,
                    )?);
                }
                return Some(GenericTypeRef::AppliedEnum {
                    tmpl_idx,
                    args: g_args,
                    span: name.span,
                });
            }
            if let Some(tmpl_idx) = reg.find_generic_record_in(unit_idx, &name.key) {
                let expected_n = reg.generic_records[tmpl_idx].param_count;
                if args.len() != expected_n {
                    let tname = reg.generic_records[tmpl_idx].name.clone();
                    diags.push(err(
                        "K0388",
                        name.span,
                        format!(
                            "`{tname}` türü {expected_n} tür parametresi bekliyor ama {} tane verdin.",
                            args.len()
                        ),
                    ));
                    return None;
                }
                let mut g_args = Vec::with_capacity(args.len());
                for a in args {
                    g_args.push(resolve_generic_type_expr(
                        a, unit_idx, param_map, reg, span, diags,
                    )?);
                }
                return Some(GenericTypeRef::AppliedRecord {
                    tmpl_idx,
                    args: g_args,
                    span: name.span,
                });
            }
            diags.push(err(
                "K0372",
                name.span,
                format!("`{}` adında genel bir tür yok.", name.text),
            ));
            None
        }
    }
}

fn unify_generic_type(
    gref: &GenericTypeRef,
    actual: &Ty,
    reg: &FuncRegistry,
    inferred: &mut [Option<Ty>],
) -> bool {
    match gref {
        GenericTypeRef::Concrete(expected) => expected == actual,
        GenericTypeRef::Param(idx) => match &inferred[*idx] {
            None => {
                inferred[*idx] = Some(actual.clone());
                true
            }
            Some(prev) => prev == actual,
        },
        GenericTypeRef::List(ic) => match actual {
            Ty::Liste(aic) => unify_generic_type(ic, aic, reg, inferred),
            _ => false,
        },
        GenericTypeRef::Dict(k, v) => match actual {
            Ty::Sozluk(ak, av) => {
                unify_generic_type(k, ak, reg, inferred) && unify_generic_type(v, av, reg, inferred)
            }
            _ => false,
        },
        GenericTypeRef::Func { params, ret } => match actual {
            Ty::Is {
                params: ap,
                ret: ar,
            } if params.len() == ap.len() => {
                for (gp, a) in params.iter().zip(ap.iter()) {
                    if !unify_generic_type(gp, a, reg, inferred) {
                        return false;
                    }
                }
                match (ret, ar) {
                    (Some(gr), Some(a)) => unify_generic_type(gr, a, reg, inferred),
                    (None, None) => true,
                    _ => false,
                }
            }
            _ => false,
        },
        GenericTypeRef::AppliedEnum { tmpl_idx, args, .. } => {
            if let Ty::Enum(eid) = actual {
                let target_id = &reg.generic_enums[*tmpl_idx].tmpl_id;
                if let Some(((_, concrete_args), _)) = reg
                    .mono_enums
                    .iter()
                    .find(|((tid, _), id)| **id == *eid && tid == target_id)
                {
                    return args
                        .iter()
                        .zip(concrete_args.iter())
                        .all(|(ga, ca)| unify_generic_type(ga, ca, reg, inferred));
                }
            }
            false
        }
        GenericTypeRef::AppliedRecord { tmpl_idx, args, .. } => {
            if let Ty::Kayit(rid) = actual {
                let target_id = &reg.generic_records[*tmpl_idx].tmpl_id;
                if let Some(((_, concrete_args), _)) = reg
                    .mono_records
                    .iter()
                    .find(|((tid, _), id)| **id == *rid && tid == target_id)
                {
                    return args
                        .iter()
                        .zip(concrete_args.iter())
                        .all(|(ga, ca)| unify_generic_type(ga, ca, reg, inferred));
                }
            }
            false
        }
    }
}

fn resolve_type_expr(
    te: &TypeExpr,
    unit_idx: usize,
    reg: &mut FuncRegistry,
    _span: Span,
    diags: &mut Vec<Diagnostic>,
) -> Ty {
    resolve_type_expr_in_env(te, unit_idx, &HashMap::new(), reg, _span, diags)
}

fn resolve_type_expr_in_env(
    te: &TypeExpr,
    unit_idx: usize,
    type_env: &HashMap<String, Ty>,
    reg: &mut FuncRegistry,
    _span: Span,
    diags: &mut Vec<Diagnostic>,
) -> Ty {
    match te {
        TypeExpr::Tam => Ty::Tam,
        TypeExpr::Ondalik => Ty::Ondalik,
        TypeExpr::Metin => Ty::Metin,
        TypeExpr::Mantik => Ty::Mantik,
        TypeExpr::Liste(ic) => Ty::Liste(Box::new(resolve_type_expr_in_env(
            ic, unit_idx, type_env, reg, _span, diags,
        ))),
        TypeExpr::Sozluk(k, v) => Ty::Sozluk(
            Box::new(resolve_type_expr_in_env(
                k, unit_idx, type_env, reg, _span, diags,
            )),
            Box::new(resolve_type_expr_in_env(
                v, unit_idx, type_env, reg, _span, diags,
            )),
        ),
        TypeExpr::Func { params, ret } => {
            let ps: Vec<Ty> = params
                .iter()
                .map(|p| resolve_type_expr_in_env(p, unit_idx, type_env, reg, _span, diags))
                .collect();
            if ps.contains(&Ty::Hata) {
                return Ty::Hata;
            }
            let r = match ret {
                Some(rt) => {
                    let resolved =
                        resolve_type_expr_in_env(rt, unit_idx, type_env, reg, _span, diags);
                    if resolved == Ty::Hata {
                        return Ty::Hata;
                    }
                    Some(Box::new(resolved))
                }
                None => None,
            };
            Ty::Is { params: ps, ret: r }
        }
        TypeExpr::Applied { module, name, args } => {
            if module.is_some() {
                diags.push(err(
                    "K0388",
                    name.span,
                    "Genel türler 12F-A aşamasında kütüphane ön eki olmadan kullanılır.",
                ));
                return Ty::Hata;
            }
            if name.key == "liste" {
                if args.len() != 1 {
                    diags.push(err(
                        "K0388",
                        name.span,
                        "`Liste` türü 1 tür parametresi bekliyor.",
                    ));
                    return Ty::Hata;
                }
                let inner =
                    resolve_type_expr_in_env(&args[0], unit_idx, type_env, reg, _span, diags);
                return if inner == Ty::Hata {
                    Ty::Hata
                } else {
                    Ty::Liste(Box::new(inner))
                };
            }
            if name.key == "sözlük" || name.key == "sozluk" {
                if args.len() != 2 {
                    diags.push(err(
                        "K0388",
                        name.span,
                        "`Sözlük` türü 2 tür parametresi bekliyor.",
                    ));
                    return Ty::Hata;
                }
                let k = resolve_type_expr_in_env(&args[0], unit_idx, type_env, reg, _span, diags);
                let v = resolve_type_expr_in_env(&args[1], unit_idx, type_env, reg, _span, diags);
                return if k == Ty::Hata || v == Ty::Hata {
                    Ty::Hata
                } else {
                    Ty::Sozluk(Box::new(k), Box::new(v))
                };
            }
            if let Some(tmpl_idx) = reg.find_generic_enum_in(unit_idx, &name.key) {
                let expected_n = reg.generic_enums[tmpl_idx].param_count;
                if args.len() != expected_n {
                    let tname = reg.generic_enums[tmpl_idx].name.clone();
                    diags.push(err(
                        "K0388",
                        name.span,
                        format!(
                            "`{tname}` türü {expected_n} tür parametresi bekliyor ama {} tane verdin.",
                            args.len()
                        ),
                    ));
                    return Ty::Hata;
                }
                let mut resolved_args = Vec::with_capacity(args.len());
                for a in args {
                    let t = resolve_type_expr_in_env(a, unit_idx, type_env, reg, _span, diags);
                    if t == Ty::Hata {
                        return Ty::Hata;
                    }
                    resolved_args.push(t);
                }
                return match reg.instantiate_generic_enum(tmpl_idx, resolved_args, name.span, diags)
                {
                    Some(eid) => Ty::Enum(eid),
                    None => Ty::Hata,
                };
            }
            if let Some(tmpl_idx) = reg.find_generic_record_in(unit_idx, &name.key) {
                let expected_n = reg.generic_records[tmpl_idx].param_count;
                if args.len() != expected_n {
                    let tname = reg.generic_records[tmpl_idx].name.clone();
                    diags.push(err(
                        "K0388",
                        name.span,
                        format!(
                            "`{tname}` türü {expected_n} tür parametresi bekliyor ama {} tane verdin.",
                            args.len()
                        ),
                    ));
                    return Ty::Hata;
                }
                let mut resolved_args = Vec::with_capacity(args.len());
                for a in args {
                    let t = resolve_type_expr_in_env(a, unit_idx, type_env, reg, _span, diags);
                    if t == Ty::Hata {
                        return Ty::Hata;
                    }
                    resolved_args.push(t);
                }
                return match reg.instantiate_generic_record(
                    tmpl_idx,
                    resolved_args,
                    name.span,
                    diags,
                ) {
                    Some(rid) => Ty::Kayit(rid),
                    None => Ty::Hata,
                };
            }
            diags.push(err(
                "K0372",
                name.span,
                format!("`{}` adında genel bir tür yok.", name.text),
            ));
            Ty::Hata
        }
        TypeExpr::Kayit { module, name } => {
            if module.is_none()
                && let Some(bound_ty) = type_env.get(&name.key)
            {
                return bound_ty.clone();
            }
            if let Some(m_id) = module {
                let ms = &reg.mod_scopes[unit_idx];
                if let Some(&target_idx) = ms.imported.get(&m_id.key) {
                    let target_ms = &reg.mod_scopes[target_idx];
                    if let Some(&rid) = target_ms.exported_records.get(&name.key) {
                        return Ty::Kayit(rid);
                    }
                    if let Some(&eid) = target_ms.exported_enums.get(&name.key) {
                        return Ty::Enum(eid);
                    }
                }
            } else {
                if let Some(tmpl_idx) = reg.find_generic_enum_in(unit_idx, &name.key) {
                    let expected_n = reg.generic_enums[tmpl_idx].param_count;
                    let tname = reg.generic_enums[tmpl_idx].name.clone();
                    diags.push(err(
                        "K0388",
                        name.span,
                        format!(
                            "`{tname}` genel bir türdür; {expected_n} tür argümanı belirtmelisin (ör. `Seçenek[tam sayı]`)."
                        ),
                    ));
                    return Ty::Hata;
                }
                if let Some(tmpl_idx) = reg.find_generic_record_in(unit_idx, &name.key) {
                    let expected_n = reg.generic_records[tmpl_idx].param_count;
                    let tname = reg.generic_records[tmpl_idx].name.clone();
                    diags.push(err(
                        "K0388",
                        name.span,
                        format!(
                            "`{tname}` genel bir türdür; {expected_n} tür argümanı belirtmelisin."
                        ),
                    ));
                    return Ty::Hata;
                }
                let ms = &reg.mod_scopes[unit_idx];
                if let Some(&eid) = ms.local_enums.get(&name.key) {
                    return Ty::Enum(eid);
                }
            }
            match resolve_record_ref(module.as_ref(), name, unit_idx, &reg.mod_scopes, diags) {
                Some(rid) => Ty::Kayit(rid),
                None => Ty::Hata,
            }
        }
    }
}

fn has_unknown(ty: &Ty) -> bool {
    match ty {
        Ty::Bilinmeyen => true,
        Ty::Liste(ic) => has_unknown(ic),
        Ty::Sozluk(k, v) => has_unknown(k) || has_unknown(v),
        _ => false,
    }
}

fn occurs_in(needle: &Ty, haystack: &Ty) -> bool {
    if needle == haystack {
        return true;
    }
    match haystack {
        Ty::Liste(ic) => occurs_in(needle, ic),
        Ty::Sozluk(k, v) => occurs_in(needle, k) || occurs_in(needle, v),
        _ => false,
    }
}

struct Binding {
    id: VarId,
    def_span: Span,
}

struct Checker<'a> {
    sm: &'a SourceMap,
    reg: &'a mut FuncRegistry,
    cur_mod: usize,
    vars: Vec<VarInfo>,
    scopes: Vec<HashMap<String, Binding>>,
    dead: HashMap<String, (String, Span)>,
    loop_depth: usize,
    in_func_idx: Option<usize>,
    in_http_route: bool,
    cur_ret: Option<Ty>,
    seen_void_ret: bool,
    enclosing_visible: HashMap<String, (TExpr, Ty, String)>,
    capture_by_key: HashMap<String, (u32, Ty)>,
    captures_out: Vec<TExpr>,
    capture_env_tys: Vec<Ty>,
    materialized_captures: HashMap<String, VarId>,
    materialized_inits: Vec<TStmt>,
    type_env: HashMap<String, Ty>,
    diags: Vec<Diagnostic>,
}

fn err(code: &'static str, span: Span, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::error(Phase::Cozumleme, code, span, msg)
}

fn terr(code: &'static str, span: Span, msg: impl Into<String>) -> Diagnostic {
    Diagnostic::error(Phase::Tur, code, span, msg)
}

impl<'a> Checker<'a> {
    fn ensure_mutable(&mut self, id: VarId, span: Span, action: &str) -> bool {
        let v = &self.vars[id.0 as usize];
        if v.is_const {
            self.diags.push(err(
                "K0365",
                span,
                format!(
                    "`{}` sabit olarak tanımlandı; üzerinde {} yapamazsın.",
                    v.name, action
                ),
            ));
            return false;
        }
        if v.readonly {
            self.diags.push(err(
                "K0324",
                span,
                format!(
                    "`{}` bir döngü değişkeni; değerini değiştiremezsin.",
                    v.name
                ),
            ));
            return false;
        }
        true
    }
}

fn distance(a: &str, b: &str) -> usize {
    let a: Vec<char> = a.chars().collect();
    let b: Vec<char> = b.chars().collect();
    let mut prev: Vec<usize> = (0..=b.len()).collect();
    for i in 1..=a.len() {
        let mut cur = vec![i; b.len() + 1];
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            cur[j] = (prev[j] + 1).min(cur[j - 1] + 1).min(prev[j - 1] + cost);
        }
        prev = cur;
    }
    prev[b.len()]
}

impl<'a> Checker<'a> {
    fn snapshot_enclosing_visible(&mut self, span: Span) -> HashMap<String, (TExpr, Ty, String)> {
        let mut out = HashMap::new();
        let enc_items: Vec<(String, Ty, String)> = self
            .enclosing_visible
            .iter()
            .map(|(k, (_, ty, shown))| (k.clone(), ty.clone(), shown.clone()))
            .collect();
        for (k, ty, shown) in enc_items {
            if let Some(cap_expr) = self.try_capture_read(&k, span) {
                out.insert(k, (cap_expr, ty, shown));
            }
        }
        for scope in &self.scopes {
            for (k, b) in scope {
                let ty = self.vars[b.id.0 as usize].ty.clone();
                let shown = self.vars[b.id.0 as usize].name.clone();
                out.insert(
                    k.clone(),
                    (
                        TExpr {
                            kind: TExprKind::Var(b.id),
                            ty: ty.clone(),
                            span,
                        },
                        ty,
                        shown,
                    ),
                );
            }
        }
        out
    }

    fn try_capture_read(&mut self, key: &str, span: Span) -> Option<TExpr> {
        if let Some((idx, ty)) = self.capture_by_key.get(key).cloned() {
            return Some(TExpr {
                kind: TExprKind::CaptureGet { index: idx },
                ty,
                span,
            });
        }
        let (parent_expr, ty, _) = self.enclosing_visible.get(key)?.clone();
        let idx = self.captures_out.len() as u32;
        self.captures_out.push(parent_expr);
        self.capture_env_tys.push(ty.clone());
        self.capture_by_key
            .insert(key.to_string(), (idx, ty.clone()));
        Some(TExpr {
            kind: TExprKind::CaptureGet { index: idx },
            ty,
            span,
        })
    }

    fn reject_if_captured_mutation(&mut self, key: &str, span: Span) -> bool {
        if self.lookup(key).is_none()
            && let Some((_, _, shown)) = self.enclosing_visible.get(key).cloned()
        {
            self.diags.push(err(
                "K0395",
                span,
                format!(
                    "`{shown}` dış kapsamdan yakalanmış salt okunur bir değerdir; anonim iş içinden değiştirilemez."
                ),
            ));
            return true;
        }
        false
    }

    fn lookup_closure_var_for_call(&mut self, key: &str, span: Span) -> Option<TExpr> {
        if let Some(b) = self.lookup(key) {
            let ty = self.vars[b.id.0 as usize].ty.clone();
            return Some(TExpr {
                kind: TExprKind::Var(b.id),
                ty,
                span,
            });
        }
        self.try_capture_read(key, span)
    }

    fn check_closure_arg(&mut self, expr: &Expr, expected: &Ty) -> TExpr {
        if let Ty::Is { params, .. } = expected {
            match &expr.kind {
                ExprKind::Closure {
                    params: cparams,
                    body,
                } => return self.check_closure(cparams, body, Some(params), expr.span),
                ExprKind::FuncRef { name, type_args } => {
                    return self.check_func_ref(name, type_args, Some(params), expr.span);
                }
                _ => {}
            }
        }
        self.expr(expr)
    }

    fn check_closure(
        &mut self,
        params: &[ClosureParam],
        body: &ClosureBody,
        expected_params: Option<&[Ty]>,
        span: Span,
    ) -> TExpr {
        if let Some(ep) = expected_params
            && ep.len() != params.len()
        {
            self.diags.push(terr(
                "K0391",
                span,
                format!(
                    "Anonim iş {} parametre bekliyor ama {} parametre yazıldı.",
                    ep.len(),
                    params.len()
                ),
            ));
            return Self::poison(span);
        }

        let mut param_tys = Vec::with_capacity(params.len());
        let mut sub_vars = Vec::with_capacity(params.len());
        let mut sub_scope = HashMap::new();

        for (i, p) in params.iter().enumerate() {
            let pty = if let Some(te) = &p.ty {
                let resolved = resolve_type_expr_in_env(
                    te,
                    self.cur_mod,
                    &self.type_env,
                    self.reg,
                    p.span,
                    &mut self.diags,
                );
                if let Some(ep) = expected_params
                    && resolved != Ty::Hata
                    && resolved != ep[i]
                {
                    self.diags.push(terr(
                        "K0391",
                        p.span,
                        format!(
                            "`{}` parametresi `{}` türünde olmalı ama `{}` yazıldı.",
                            p.name.text,
                            ep[i].ad(),
                            resolved.ad()
                        ),
                    ));
                    return Self::poison(span);
                }
                resolved
            } else if let Some(ep) = expected_params {
                ep[i].clone()
            } else {
                self.diags.push(err(
                    "K0391",
                    p.span,
                    format!(
                        "`{}` parametresinin türünü belirtmelisin (ör. `{} tam sayı`).",
                        p.name.text, p.name.text
                    ),
                ));
                return Self::poison(span);
            };
            if pty == Ty::Hata {
                return Self::poison(span);
            }
            let vid = VarId(sub_vars.len() as u32);
            sub_vars.push(VarInfo {
                name: p.name.text.clone(),
                ty: pty.clone(),
                readonly: true,
                is_const: true,
            });
            sub_scope.insert(
                p.name.key.clone(),
                Binding {
                    id: vid,
                    def_span: p.span,
                },
            );
            param_tys.push(pty);
        }

        let enclosing_visible = self.snapshot_enclosing_visible(span);
        let idx = self.reg.funcs.len();
        self.reg.funcs.push(None);
        self.reg.states.push(InstState::Checking(None));

        let mut sub = Checker {
            sm: self.sm,
            reg: self.reg,
            cur_mod: self.cur_mod,
            vars: sub_vars,
            scopes: vec![sub_scope],
            dead: HashMap::new(),
            loop_depth: 0,
            in_func_idx: Some(idx),
            in_http_route: false,
            cur_ret: None,
            seen_void_ret: false,
            enclosing_visible,
            capture_by_key: HashMap::new(),
            captures_out: Vec::new(),
            capture_env_tys: Vec::new(),
            materialized_captures: HashMap::new(),
            materialized_inits: Vec::new(),
            type_env: self.type_env.clone(),
            diags: Vec::new(),
        };

        let (mut tbody, ret_ty) = match body {
            ClosureBody::Single(e) => {
                let te = sub.expr(e);
                let rty = if te.ty == Ty::Hata {
                    None
                } else {
                    Some(te.ty.clone())
                };
                let sp = te.span;
                (
                    vec![TStmt {
                        kind: TStmtKind::Return(Some(te)),
                        span: sp,
                    }],
                    rty,
                )
            }
            ClosureBody::Block(stmts) => {
                let b = sub.block_stmts(stmts, false);
                let rty = sub.cur_ret.clone();
                (b, rty)
            }
        };

        let captures_out = sub.captures_out;
        let capture_env_tys = sub.capture_env_tys;
        let sub_vars = sub.vars;
        if !sub.materialized_inits.is_empty() {
            let mut combined = sub.materialized_inits;
            combined.extend(tbody);
            tbody = combined;
        }
        self.diags.extend(sub.diags);
        self.reg.funcs[idx] = Some(TFunc {
            symbol_name: format!("__kadir_kapama_{idx}"),
            param_count: params.len(),
            is_closure: true,
            closure_env: capture_env_tys,
            vars: sub_vars,
            ret: ret_ty.clone(),
            body: tbody,
        });

        TExpr {
            kind: TExprKind::Closure {
                func_idx: idx as u32,
                captures: captures_out,
            },
            ty: Ty::Is {
                params: param_tys,
                ret: ret_ty.map(Box::new),
            },
            span,
        }
    }

    fn resolve_func_type_args(
        &mut self,
        def: &FuncDefInfo,
        explicit_type_args: &[TypeExpr],
        actual_arg_tys: &[Ty],
        span: Span,
    ) -> Option<Vec<Ty>> {
        if def.type_params.is_empty() {
            if !explicit_type_args.is_empty() {
                self.diags.push(err(
                    "K0388",
                    span,
                    format!("`{}` işi genel tür parametresi almaz.", def.name.text),
                ));
                return None;
            }
            return Some(Vec::new());
        }

        let param_map: HashMap<String, usize> = def
            .type_params
            .iter()
            .enumerate()
            .map(|(i, p)| (p.key.clone(), i))
            .collect();
        let mut resolved: Vec<Option<Ty>> = vec![None; def.type_params.len()];

        if !explicit_type_args.is_empty() {
            if explicit_type_args.len() != def.type_params.len() {
                self.diags.push(err(
                    "K0388",
                    span,
                    format!(
                        "`{}` işi {} tür parametresi bekliyor ama {} tane verdin.",
                        def.name.text,
                        def.type_params.len(),
                        explicit_type_args.len()
                    ),
                ));
                return None;
            }
            for (i, ta) in explicit_type_args.iter().enumerate() {
                let ty = resolve_type_expr_in_env(
                    ta,
                    self.cur_mod,
                    &self.type_env,
                    self.reg,
                    span,
                    &mut self.diags,
                );
                if ty == Ty::Hata {
                    return None;
                }
                resolved[i] = Some(ty);
            }
        }

        for (fp, actual_ty) in def.params.iter().zip(actual_arg_tys.iter()) {
            let Some(pt_expr) = &fp.ty else {
                continue;
            };
            let gref = resolve_generic_type_expr(
                pt_expr,
                def.owner_mod,
                &param_map,
                self.reg,
                fp.name.span,
                &mut self.diags,
            )?;
            let snapshot = resolved.clone();
            if !unify_generic_type(&gref, actual_ty, self.reg, &mut resolved) {
                let mut fresh = vec![None; def.type_params.len()];
                if unify_generic_type(&gref, actual_ty, self.reg, &mut fresh) {
                    for (idx, (prev_opt, new_opt)) in snapshot.iter().zip(fresh.iter()).enumerate()
                    {
                        if let (Some(prev_t), Some(new_t)) = (prev_opt, new_opt)
                            && prev_t != new_t
                        {
                            self.diags.push(terr(
                                "K0390",
                                span,
                                format!(
                                    "`{}` işinde `{}` tür parametresi için çelişkili türler (`{}` ve `{}`) verildi.",
                                    def.name.text,
                                    def.type_params[idx].text,
                                    prev_t.ad(),
                                    new_t.ad()
                                ),
                            ));
                            return None;
                        }
                    }
                }
                self.diags.push(terr(
                    "K0346",
                    span,
                    format!(
                        "`{}` işinin `{}` parametresi beklenen türle uyuşmuyor (`{}`).",
                        def.name.text,
                        fp.name.text,
                        actual_ty.ad()
                    ),
                ));
                return None;
            }
        }

        for (i, slot) in resolved.iter().enumerate() {
            if slot.is_none() {
                self.diags.push(err(
                    "K0389",
                    span,
                    format!(
                        "`{}` işinin `{}` tür parametresi argümanlardan çıkarılamadı; `{}[...]` ile açıkça belirt.",
                        def.name.text, def.type_params[i].text, def.name.text
                    ),
                ));
                return None;
            }
        }
        Some(resolved.into_iter().map(Option::unwrap).collect())
    }

    fn check_func_ref(
        &mut self,
        id: &Ident,
        type_args: &[TypeExpr],
        expected_params: Option<&[Ty]>,
        span: Span,
    ) -> TExpr {
        if let Some(v) = self.lookup_closure_var_for_call(&id.key, span) {
            if !type_args.is_empty() {
                self.diags.push(err(
                    "K0388",
                    span,
                    format!("`{}` bir kapama değişkenidir; tür argümanı almaz.", id.text),
                ));
                return Self::poison(span);
            }
            if matches!(v.ty, Ty::Is { .. }) {
                return v;
            }
            self.diags.push(terr(
                "K0392",
                span,
                format!("`{}` bir iş değeri değil (`{}`).", id.text, v.ty.ad()),
            ));
            return Self::poison(span);
        }

        let ms = &self.reg.mod_scopes[self.cur_mod];
        let Some(global_key) = ms.local_funcs.get(&id.key).cloned() else {
            self.diags.push(err(
                "K0344",
                id.span,
                format!("`{}` diye bir iş bulamadım.", id.text),
            ));
            return Self::poison(span);
        };
        let Some(def) = self.reg.defs.get(&global_key).cloned() else {
            return Self::poison(span);
        };

        let (concrete_type_args, arg_tys): (Vec<Ty>, Vec<Ty>) = if let Some(ep) = expected_params {
            if ep.len() != def.params.len() {
                self.diags.push(terr(
                    "K0345",
                    span,
                    format!(
                        "`{}` işi {} parametre alıyor ama burada {} bekleniyor.",
                        id.text,
                        def.params.len(),
                        ep.len()
                    ),
                ));
                return Self::poison(span);
            }
            let Some(cta) = self.resolve_func_type_args(&def, type_args, ep, span) else {
                return Self::poison(span);
            };
            (cta, ep.to_vec())
        } else if !def.type_params.is_empty() && !type_args.is_empty() {
            let Some(cta) = self.resolve_func_type_args(&def, type_args, &[], span) else {
                return Self::poison(span);
            };
            let local_env: HashMap<String, Ty> = def
                .type_params
                .iter()
                .zip(cta.iter())
                .map(|(tp, ty)| (tp.key.clone(), ty.clone()))
                .collect();
            let mut concrete_params = Vec::with_capacity(def.params.len());
            for fp in &def.params {
                let Some(pte) = &fp.ty else {
                    self.diags.push(err(
                        "K0392",
                        span,
                        format!(
                            "`{}` işinin `{}` parametresi türsüz olduğu için bağlamdan tür çıkarımı gerekir.",
                            id.text, fp.name.text
                        ),
                    ));
                    return Self::poison(span);
                };
                let pt = resolve_type_expr_in_env(
                    pte,
                    def.owner_mod,
                    &local_env,
                    self.reg,
                    fp.name.span,
                    &mut self.diags,
                );
                if pt == Ty::Hata {
                    return Self::poison(span);
                }
                concrete_params.push(pt);
            }
            (cta, concrete_params)
        } else if def.params.is_empty() {
            let Some(cta) = self.resolve_func_type_args(&def, type_args, &[], span) else {
                return Self::poison(span);
            };
            (cta, Vec::new())
        } else {
            self.diags.push(err(
                "K0392",
                span,
                format!(
                    "`{}` işinin parametre türleri bağlamdan çıkarılamadı; anonim iş (`bir iş olarak ...`) kullan veya tür bilgisi veren bir bağlamda geçir.",
                    id.text
                ),
            ));
            return Self::poison(span);
        };

        let Some((target_idx, ret_ty)) =
            self.instantiate_func(&def, &concrete_type_args, &arg_tys, span)
        else {
            return Self::poison(span);
        };

        // Sıfır-yakalamalı sarıcı fonksiyon oluştur
        let wrap_idx = self.reg.funcs.len();
        self.reg.funcs.push(None);
        self.reg.states.push(InstState::Checking(None));
        let mut w_vars = Vec::with_capacity(arg_tys.len() + 1);
        let mut call_args = Vec::with_capacity(arg_tys.len());
        for (i, pt) in arg_tys.iter().enumerate() {
            let vid = VarId(i as u32);
            w_vars.push(VarInfo {
                name: format!("_p{i}"),
                ty: pt.clone(),
                readonly: true,
                is_const: true,
            });
            call_args.push(TExpr {
                kind: TExprKind::Var(vid),
                ty: pt.clone(),
                span,
            });
        }
        let mut body = Vec::new();
        if let Some(rt) = &ret_ty {
            let res_vid = VarId(w_vars.len() as u32);
            w_vars.push(VarInfo {
                name: "_sonuc".to_string(),
                ty: rt.clone(),
                readonly: false,
                is_const: false,
            });
            body.push(TStmt {
                kind: TStmtKind::FuncCall {
                    func_idx: target_idx as u32,
                    args: call_args,
                    result_into: Some(res_vid),
                },
                span,
            });
            body.push(TStmt {
                kind: TStmtKind::Return(Some(TExpr {
                    kind: TExprKind::Var(res_vid),
                    ty: rt.clone(),
                    span,
                })),
                span,
            });
        } else {
            body.push(TStmt {
                kind: TStmtKind::FuncCall {
                    func_idx: target_idx as u32,
                    args: call_args,
                    result_into: None,
                },
                span,
            });
        }

        self.reg.funcs[wrap_idx] = Some(TFunc {
            symbol_name: format!("__kadir_sarici_{wrap_idx}_{}", def.name.key),
            param_count: arg_tys.len(),
            is_closure: true,
            closure_env: Vec::new(),
            vars: w_vars,
            ret: ret_ty.clone(),
            body,
        });

        TExpr {
            kind: TExprKind::Closure {
                func_idx: wrap_idx as u32,
                captures: Vec::new(),
            },
            ty: Ty::Is {
                params: arg_tys,
                ret: ret_ty.map(Box::new),
            },
            span,
        }
    }

    fn resolve_higher_order_list_and_result(
        &mut self,
        target: &WordRef,
        verb: &str,
        result_var: &Ident,
        span: Span,
    ) -> Option<(VarId, Ty)> {
        let tid = self.resolve_word_ref(target, &[Some(Case::Accusative)], verb, false)?;
        let elem_ty = match self.vars[tid.0 as usize].ty.clone() {
            Ty::Liste(ic) if *ic == Ty::Bilinmeyen => {
                self.diags.push(err(
                    "K0331",
                    span,
                    format!(
                        "`{}` boş bir liste; önce eleman türü belirlenmeli.",
                        self.vars[tid.0 as usize].name
                    ),
                ));
                return None;
            }
            Ty::Liste(ic) => *ic,
            Ty::Hata => return None,
            other => {
                self.diags.push(terr(
                    "K0332",
                    span,
                    format!(
                        "`{verb}` yalnızca listelerde çalışır; burada `{}` var.",
                        other.ad()
                    ),
                ));
                return None;
            }
        };
        if let Some(prev) = self.lookup(&result_var.key) {
            let line = self.line_of(prev.def_span);
            let shown = self.vars[prev.id.0 as usize].name.clone();
            self.diags.push(err(
                "K0304",
                result_var.span,
                format!(
                    "`{shown}` zaten var ({line}. satırda tanımlamıştın). Başka bir ad kullan."
                ),
            ));
            return None;
        }
        Some((tid, elem_ty))
    }

    fn bind_result_var(&mut self, result_var: &Ident, ty: Ty) -> VarId {
        let vid = VarId(self.vars.len() as u32);
        self.vars.push(VarInfo {
            name: result_var.text.clone(),
            ty,
            readonly: false,
            is_const: false,
        });
        self.scopes.last_mut().expect("kapsam").insert(
            result_var.key.clone(),
            Binding {
                id: vid,
                def_span: result_var.span,
            },
        );
        vid
    }

    fn check_list_filter(
        &mut self,
        target: &WordRef,
        pred: &Expr,
        result_var: &Ident,
        span: Span,
    ) -> Option<TStmt> {
        let (tid, elem_ty) =
            self.resolve_higher_order_list_and_result(target, "süz", result_var, span)?;
        let expected_fn = Ty::Is {
            params: vec![elem_ty.clone()],
            ret: Some(Box::new(Ty::Mantik)),
        };
        let tpred = self.check_closure_arg(pred, &expected_fn);
        if tpred.ty == Ty::Hata {
            return None;
        }
        if tpred.ty != expected_fn {
            self.diags.push(terr(
                "K0391",
                pred.span,
                format!(
                    "`süz` koşulu `{}` türünde olmalı ama `{}` verildi.",
                    expected_fn.ad(),
                    tpred.ty.ad()
                ),
            ));
            return None;
        }
        let rvid = self.bind_result_var(result_var, Ty::Liste(Box::new(elem_ty)));
        Some(TStmt {
            kind: TStmtKind::ListFilter {
                target: tid,
                pred: tpred,
                result_into: rvid,
            },
            span,
        })
    }

    fn check_list_map(
        &mut self,
        target: &WordRef,
        mapper: &Expr,
        result_var: &Ident,
        span: Span,
    ) -> Option<TStmt> {
        let (tid, elem_ty) =
            self.resolve_higher_order_list_and_result(target, "dönüştür", result_var, span)?;
        let expected_any = Ty::Is {
            params: vec![elem_ty.clone()],
            ret: None,
        };
        let tmap = self.check_closure_arg(mapper, &expected_any);
        if tmap.ty == Ty::Hata {
            return None;
        }
        let out_ty = match &tmap.ty {
            Ty::Is {
                params,
                ret: Some(r),
            } if params.len() == 1 && params[0] == elem_ty => (**r).clone(),
            _ => {
                self.diags.push(terr(
                    "K0391",
                    mapper.span,
                    format!(
                        "`dönüştür` işi `({} -> <tür>)` biçiminde olmalı ama `{}` verildi.",
                        elem_ty.ad(),
                        tmap.ty.ad()
                    ),
                ));
                return None;
            }
        };
        let rvid = self.bind_result_var(result_var, Ty::Liste(Box::new(out_ty)));
        Some(TStmt {
            kind: TStmtKind::ListMap {
                target: tid,
                mapper: tmap,
                result_into: rvid,
            },
            span,
        })
    }

    fn check_list_fold(
        &mut self,
        target: &WordRef,
        init: &Expr,
        folder: &Expr,
        result_var: &Ident,
        span: Span,
    ) -> Option<TStmt> {
        let (tid, elem_ty) =
            self.resolve_higher_order_list_and_result(target, "katla", result_var, span)?;
        let tinit = self.expr(init);
        if tinit.ty == Ty::Hata {
            return None;
        }
        let acc_ty = tinit.ty.clone();
        let expected_fn = Ty::Is {
            params: vec![acc_ty.clone(), elem_ty.clone()],
            ret: Some(Box::new(acc_ty.clone())),
        };
        let tfold = self.check_closure_arg(folder, &expected_fn);
        if tfold.ty == Ty::Hata {
            return None;
        }
        if tfold.ty != expected_fn {
            self.diags.push(terr(
                "K0391",
                folder.span,
                format!(
                    "`katla` birleştiricisi `{}` türünde olmalı ama `{}` verildi.",
                    expected_fn.ad(),
                    tfold.ty.ad()
                ),
            ));
            return None;
        }
        let rvid = self.bind_result_var(result_var, acc_ty);
        Some(TStmt {
            kind: TStmtKind::ListFold {
                target: tid,
                init: tinit,
                folder: tfold,
                result_into: rvid,
            },
            span,
        })
    }

    fn lookup(&self, key: &str) -> Option<&Binding> {
        self.scopes.iter().rev().find_map(|s| s.get(key))
    }

    fn all_visible_keys(&self) -> Vec<String> {
        let mut out = Vec::new();
        for scope in &self.scopes {
            for k in scope.keys() {
                out.push(k.clone());
            }
        }
        out
    }

    fn closest(&self, key: &str) -> Option<String> {
        let mut best: Option<(usize, String)> = None;
        for scope in &self.scopes {
            for (k, b) in scope {
                let d = distance(key, k);
                let limit = if key.chars().count() <= 3 { 1 } else { 2 };
                if d <= limit && d > 0 && best.as_ref().is_none_or(|(bd, _)| d < *bd) {
                    best = Some((d, self.vars[b.id.0 as usize].name.clone()));
                }
            }
        }
        best.map(|(_, n)| n)
    }

    fn line_of(&self, span: Span) -> usize {
        self.sm.line_col(span.start).0
    }

    fn undefined(&mut self, id: &Ident, update: bool) {
        let name = &id.text;
        let mut d = if let Some((shown, def)) = self.dead.get(&id.key) {
            err(
                "K0301",
                id.span,
                format!(
                    "`{name}` yalnızca {}. satırdaki bölümün içinde vardı ve o bölüm bitince yok oldu. `{shown}` değerini dışarıda kullanacaksan, bölüme girmeden önce tanımlamalısın.",
                    self.line_of(*def)
                ),
            )
        } else if update {
            err(
                "K0302",
                id.span,
                format!(
                    "`{name}` diye bir değişken bulamadım, bu yüzden değerini güncelleyemem. Yeni bir değişken oluşturacaksan `artık` demeden `{name} … olsun.` yaz."
                ),
            )
        } else {
            err(
                "K0300",
                id.span,
                format!(
                    "`{name}` diye bir değişken bulamadım. Önce `{name}` için bir değer belirlemelisin. Örneğin `{name} 0 olsun.`"
                ),
            )
        };
        if let Some(s) = self.closest(&id.key) {
            d = d.with_help(format!(
                "Benzer bir değişken var: `{s}`. Onu mu kastetmiştin?"
            ));
        }
        self.diags.push(d);
    }

    fn block_stmts(&mut self, stmts: &[Stmt], new_scope: bool) -> Vec<TStmt> {
        if new_scope {
            self.scopes.push(HashMap::new());
        }
        let out: Vec<TStmt> = stmts.iter().filter_map(|s| self.stmt(s)).collect();
        if new_scope {
            let scope = self.scopes.pop().expect("kapsam yığını boş olamaz");
            for (k, b) in scope {
                self.dead
                    .insert(k, (self.vars[b.id.0 as usize].name.clone(), b.def_span));
            }
        }
        out
    }

    /// Türkçe ek motoru ile değişken başvurusu çözer.
    fn materialize_captured_local(&mut self, key: &str, span: Span) -> VarId {
        if let Some(&vid) = self.materialized_captures.get(key) {
            return vid;
        }
        let cap_expr = self
            .try_capture_read(key, span)
            .expect("enclosing_visible içinde bulunmalı");
        let vid = VarId(self.vars.len() as u32);
        self.vars.push(VarInfo {
            name: format!("__cap_{key}"),
            ty: cap_expr.ty.clone(),
            readonly: true,
            is_const: true,
        });
        self.materialized_captures.insert(key.to_string(), vid);
        self.materialized_inits.push(TStmt {
            kind: TStmtKind::Define(vid, cap_expr),
            span,
        });
        vid
    }

    fn resolve_word_ref(
        &mut self,
        target: &WordRef,
        allowed: &[Option<Case>],
        verb: &str,
        update: bool,
    ) -> Option<VarId> {
        match target {
            WordRef::Apostrophe { word, suffix, span } => {
                let Some(b) = self.lookup(&word.key) else {
                    if update && self.reject_if_captured_mutation(&word.key, word.span) {
                        return None;
                    }
                    if !update && self.enclosing_visible.contains_key(&word.key) {
                        let ok = allowed.iter().any(|c| match c {
                            Some(case) => morph::suffix_belongs(*case, suffix),
                            None => false,
                        });
                        if !ok {
                            let want = allowed
                                .iter()
                                .flatten()
                                .map(|c| c.ad())
                                .collect::<Vec<_>>()
                                .join(" veya ");
                            self.diags.push(err(
                                "K0306",
                                *span,
                                format!(
                                    "`{verb}` ile {want} eki kullanılır; `'{suffix}` bu ek değil."
                                ),
                            ));
                            return None;
                        }
                        return Some(self.materialize_captured_local(&word.key, *span));
                    }
                    self.undefined(word, update);
                    return None;
                };
                let id = b.id;
                let ok = allowed.iter().any(|c| match c {
                    Some(case) => morph::suffix_belongs(*case, suffix),
                    None => false,
                });
                if !ok {
                    let want = allowed
                        .iter()
                        .flatten()
                        .map(|c| c.ad())
                        .collect::<Vec<_>>()
                        .join(" veya ");
                    self.diags.push(err(
                        "K0306",
                        *span,
                        format!("`{verb}` ile {want} eki kullanılır; `'{suffix}` bu ek değil."),
                    ));
                    return None;
                }
                Some(id)
            }
            WordRef::Word(id) => {
                let known = self.all_visible_keys();
                match morph::resolve_word(&id.text, &known, allowed) {
                    ResolveResult::Unique(cand) => self.lookup(&cand.stem_key).map(|b| b.id),
                    ResolveResult::Ambiguous(cands) => {
                        let isimler: Vec<String> = cands
                            .iter()
                            .filter_map(|c| {
                                self.lookup(&c.stem_key)
                                    .map(|b| self.vars[b.id.0 as usize].name.clone())
                            })
                            .collect();
                        self.diags.push(err(
                            "K0304",
                            id.span,
                            format!(
                                "Kullandığın `{}` kelimesini birden fazla değişkenle eşleştirebiliyorum ({}). Hangisini kastettiğini anlayamadım. Değişken adlarından birini değiştirmeni öneririm.",
                                id.text,
                                isimler.join(", ")
                            ),
                        ));
                        None
                    }
                    ResolveResult::NotFound { apostrophe_hint } => {
                        if !self.enclosing_visible.is_empty() {
                            let enc_keys: Vec<String> =
                                self.enclosing_visible.keys().cloned().collect();
                            if let ResolveResult::Unique(cand) =
                                morph::resolve_word(&id.text, &enc_keys, allowed)
                            {
                                if update {
                                    if self.reject_if_captured_mutation(&cand.stem_key, id.span) {
                                        return None;
                                    }
                                } else {
                                    return Some(
                                        self.materialize_captured_local(&cand.stem_key, id.span),
                                    );
                                }
                            }
                        }
                        if let Some(hint) = apostrophe_hint {
                            self.diags.push(err(
                                "K0305",
                                id.span,
                                format!(
                                    "`{}` kelimesine ek yazarken kökü anlayamadım. Kesme işaretiyle yaz: `{hint}`.",
                                    id.text
                                ),
                            ));
                        } else {
                            self.undefined(id, update);
                        }
                        None
                    }
                }
            }
        }
    }

    fn require_list(&mut self, id: VarId, span: Span, verb: &str) -> Option<Ty> {
        match &self.vars[id.0 as usize].ty {
            Ty::Liste(ic) => Some((**ic).clone()),
            Ty::Hata => None,
            diger => {
                self.diags.push(terr(
                    "K0326",
                    span,
                    format!(
                        "`{}` bir liste değil ({}); bu işleme `{verb}` diyemem.",
                        self.vars[id.0 as usize].name,
                        diger.ad()
                    ),
                ));
                None
            }
        }
    }

    /// Sözlük anahtar türünü doğrular ve sabitler.
    fn unify_dict_key(&mut self, id: VarId, key_ty: &Ty, span: Span) -> bool {
        if *key_ty == Ty::Hata {
            return false;
        }
        if !matches!(key_ty, Ty::Tam | Ty::Metin | Ty::Mantik) {
            self.diags.push(terr(
                "K0331",
                span,
                format!(
                    "Sözlük anahtarı yalnızca tam sayı, metin veya doğru/yanlış olabilir; {} anahtar olamaz.",
                    key_ty.ad()
                ),
            ));
            return false;
        }
        let cur = self.vars[id.0 as usize].ty.clone();
        let Ty::Sozluk(k, v) = cur else { return false };
        if *k == Ty::Bilinmeyen {
            self.vars[id.0 as usize].ty = Ty::Sozluk(Box::new(key_ty.clone()), v);
            return true;
        }
        if *k != *key_ty {
            self.diags.push(terr(
                "K0328",
                span,
                format!(
                    "`{}` sözlüğünün anahtarları {} türünde; {} kullanamam.",
                    self.vars[id.0 as usize].name,
                    k.ad(),
                    key_ty.ad()
                ),
            ));
            return false;
        }
        true
    }

    fn unify_dict_val(&mut self, id: VarId, val_ty: &Ty, span: Span) -> bool {
        if *val_ty == Ty::Hata {
            return false;
        }
        let cur = self.vars[id.0 as usize].ty.clone();
        let Ty::Sozluk(k, v) = cur else { return false };
        if *v == Ty::Bilinmeyen {
            if occurs_in(&Ty::Sozluk(k.clone(), Box::new(val_ty.clone())), val_ty) {
                self.diags.push(terr(
                    "K0327",
                    span,
                    "Bir sözlüğü kendi değer türü olarak kullanamam (sonsuz tür oluşur).",
                ));
                return false;
            }
            self.vars[id.0 as usize].ty = Ty::Sozluk(k, Box::new(val_ty.clone()));
            return true;
        }
        if *v != *val_ty {
            self.diags.push(terr(
                "K0328",
                span,
                format!(
                    "`{}` sözlüğü değer olarak {} tutuyor; içine {} koyamam.",
                    self.vars[id.0 as usize].name,
                    v.ad(),
                    val_ty.ad()
                ),
            ));
            return false;
        }
        true
    }

    /// Liste eleman türü `Bilinmeyen` ise `item_ty` ile sabitler; değilse uyumu denetler.
    fn unify_list_elem(&mut self, id: VarId, item_ty: &Ty, span: Span) -> bool {
        if *item_ty == Ty::Hata {
            return false;
        }
        let cur = self.vars[id.0 as usize].ty.clone();
        let Ty::Liste(ref ic) = cur else { return false };
        if **ic == Ty::Bilinmeyen {
            if occurs_in(&cur, item_ty) {
                self.diags.push(terr(
                    "K0327",
                    span,
                    "Bir listeyi kendi eleman türü olarak kullanamam (sonsuz tür oluşur).",
                ));
                return false;
            }
            self.vars[id.0 as usize].ty = Ty::Liste(Box::new(item_ty.clone()));
            return true;
        }
        if **ic != *item_ty {
            self.diags.push(terr(
                "K0328",
                span,
                format!(
                    "`{}` listesi {} tutuyor; içine {} koyamam.",
                    self.vars[id.0 as usize].name,
                    ic.ad(),
                    item_ty.ad()
                ),
            ));
            return false;
        }
        true
    }

    fn stmt(&mut self, s: &Stmt) -> Option<TStmt> {
        match &s.kind {
            StmtKind::Say(e) => {
                if let ExprKind::Template(parts) = &e.kind {
                    let mut tparts = Vec::with_capacity(parts.len());
                    for p in parts {
                        match p {
                            TemplatePart::Lit(l) => tparts.push(TTemplatePart::Lit(l.clone())),
                            TemplatePart::Var(id) => match self.lookup(&id.key) {
                                Some(b) => {
                                    let vid = b.id;
                                    let ty = self.vars[vid.0 as usize].ty.clone();
                                    tparts.push(TTemplatePart::Var(vid, ty));
                                }
                                None => {
                                    if let Some(cap) = self.try_capture_read(&id.key, id.span) {
                                        if let TExprKind::CaptureGet { index } = cap.kind {
                                            tparts.push(TTemplatePart::Capture(index, cap.ty));
                                        }
                                    } else {
                                        self.undefined(id, false);
                                    }
                                }
                            },
                        }
                    }
                    return Some(TStmt {
                        kind: TStmtKind::SayTemplate(tparts),
                        span: s.span,
                    });
                }
                let v = self.expr(e);
                if matches!(v.ty, Ty::Is { .. }) {
                    self.diags.push(terr(
                        "K0394",
                        e.span,
                        "İş (closure) değerleri `de.` ile doğrudan yazdırılamaz.",
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::Say(v),
                    span: s.span,
                })
            }
            StmtKind::Define {
                name,
                value,
                is_const,
            } => {
                let v = self.expr(value);
                if let Some(b) = self.lookup(&name.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        name.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Değerini değiştirmek istiyorsan `{shown} artık … olsun.` yaz."
                        ),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: name.text.clone(),
                    ty: v.ty.clone(),
                    readonly: false,
                    is_const: *is_const,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    name.key.clone(),
                    Binding {
                        id,
                        def_span: name.span,
                    },
                );
                self.dead.remove(&name.key);
                Some(TStmt {
                    kind: TStmtKind::Define(id, v),
                    span: s.span,
                })
            }
            StmtKind::Update { name, value } => {
                let v = self.expr(value);
                let Some(b) = self.lookup(&name.key) else {
                    if self.reject_if_captured_mutation(&name.key, name.span) {
                        return None;
                    }
                    self.undefined(name, true);
                    return None;
                };
                let id = b.id;
                let def_line = self.line_of(b.def_span);
                if !self.ensure_mutable(id, name.span, "yeniden atama") {
                    return None;
                }
                let vt = self.vars[id.0 as usize].ty.clone();
                if v.ty != Ty::Hata && vt != Ty::Hata && v.ty != vt {
                    // Boş liste güncelleme
                    if matches!((&vt, &v.ty), (Ty::Liste(a), Ty::Liste(b)) if **b == Ty::Bilinmeyen && **a != Ty::Bilinmeyen)
                    {
                        return Some(TStmt {
                            kind: TStmtKind::Update(id, v),
                            span: s.span,
                        });
                    }
                    let mut hint = String::new();
                    if vt == Ty::Ondalik && v.ty == Ty::Tam {
                        hint = " Ondalıklı bir değişkene tam sayı vermek için `2.0` gibi nokta ile yazabilirsin.".into();
                    }
                    self.diags.push(terr(
                        "K0310",
                        value.span,
                        format!(
                            "`{}` değişkeni {} tutuyor ({def_line}. satırda öyle başlattın) ama ona {} vermek istiyorsun. Bir değişkenin türü sonradan değişemez; başka bir ad kullanabilirsin.{hint}",
                            self.vars[id.0 as usize].name,
                            vt.ad(),
                            v.ty.ad()
                        ),
                    ));
                    return None;
                }
                Some(TStmt {
                    kind: TStmtKind::Update(id, v),
                    span: s.span,
                })
            }
            StmtKind::Adjust {
                target,
                amount,
                subtract,
            } => {
                let amt = self.expr(amount);
                let id = self.resolve_word_ref(
                    target,
                    &[None, Some(Case::Accusative)],
                    "artır/azalt",
                    true,
                )?;
                if !self.ensure_mutable(id, s.span, "artırma/azaltma") {
                    return None;
                }
                let vt = self.vars[id.0 as usize].ty.clone();
                if vt == Ty::Hata || amt.ty == Ty::Hata {
                    return None;
                }
                if !vt.sayisal() {
                    self.diags.push(terr(
                        "K0322",
                        s.span,
                        format!(
                            "`{}` bir sayı değil ({}); yalnızca sayılar artırılıp azaltılabilir.",
                            self.vars[id.0 as usize].name,
                            vt.ad()
                        ),
                    ));
                    return None;
                }
                if !amt.ty.sayisal() {
                    self.diags.push(terr(
                        "K0322",
                        amount.span,
                        format!(
                            "Artırma/azaltma miktarı sayı olmalı ama burada {} var.",
                            amt.ty.ad()
                        ),
                    ));
                    return None;
                }
                if vt == Ty::Tam && amt.ty == Ty::Ondalik {
                    self.diags.push(terr(
                        "K0322",
                        amount.span,
                        format!(
                            "`{}` bir tam sayı; ona ondalıklı sayı ({}) ekleyemem.",
                            self.vars[id.0 as usize].name,
                            amt.ty.ad()
                        ),
                    ));
                    return None;
                }
                let amt = if vt == Ty::Ondalik && amt.ty == Ty::Tam {
                    Self::widen(amt)
                } else {
                    amt
                };
                let lhs = TExpr {
                    kind: TExprKind::Var(id),
                    ty: vt.clone(),
                    span: s.span,
                };
                let op = if *subtract { TBin::Sub } else { TBin::Add };
                let sum = TExpr {
                    kind: TExprKind::Bin(op, Box::new(lhs), Box::new(amt)),
                    ty: vt,
                    span: s.span,
                };
                Some(TStmt {
                    kind: TStmtKind::Update(id, sum),
                    span: s.span,
                })
            }
            StmtKind::ListPush { target, item } => {
                let it = self.expr(item);
                let id = self.resolve_word_ref(target, &[Some(Case::Dative)], "ekle", true)?;
                if !self.ensure_mutable(id, s.span, "eleman ekleme") {
                    return None;
                }
                if self.vars[id.0 as usize].ty == Ty::Json {
                    if !matches!(
                        it.ty,
                        Ty::Tam | Ty::Ondalik | Ty::Mantik | Ty::Metin | Ty::Json | Ty::Hata
                    ) {
                        self.diags.push(terr(
                            "K0355",
                            item.span,
                            format!("JSON dizisine {} eklenemez.", it.ty.ad()),
                        ));
                    }
                    return Some(TStmt {
                        kind: TStmtKind::JsonPush {
                            target: id,
                            item: it,
                        },
                        span: s.span,
                    });
                }
                self.require_list(id, s.span, "ekle")?;
                self.unify_list_elem(id, &it.ty, item.span);
                Some(TStmt {
                    kind: TStmtKind::ListPush {
                        target: id,
                        item: it,
                    },
                    span: s.span,
                })
            }
            StmtKind::ListRemoveVal { target, item } => {
                let it = self.expr(item);
                let id = self.resolve_word_ref(target, &[Some(Case::Ablative)], "çıkar", true)?;
                if !self.ensure_mutable(id, s.span, "eleman çıkarma") {
                    return None;
                }
                match self.vars[id.0 as usize].ty.clone() {
                    Ty::Liste(_) => {
                        self.unify_list_elem(id, &it.ty, item.span);
                        Some(TStmt {
                            kind: TStmtKind::ListRemoveVal {
                                target: id,
                                item: it,
                            },
                            span: s.span,
                        })
                    }
                    Ty::Sozluk(_, _) => {
                        self.unify_dict_key(id, &it.ty, item.span);
                        Some(TStmt {
                            kind: TStmtKind::DictRemove {
                                target: id,
                                key: it,
                            },
                            span: s.span,
                        })
                    }
                    Ty::Json => {
                        if it.ty != Ty::Metin && it.ty != Ty::Hata {
                            self.diags.push(terr(
                                "K0355",
                                item.span,
                                format!("JSON nesnesinden alan çıkarmak için metin anahtar vermelisin ama burada {} var.", it.ty.ad()),
                            ));
                        }
                        Some(TStmt {
                            kind: TStmtKind::JsonRemove {
                                target: id,
                                key: it,
                            },
                            span: s.span,
                        })
                    }
                    Ty::Hata => None,
                    diger => {
                        self.diags.push(terr(
                            "K0326",
                            s.span,
                            format!(
                                "`{}` bir liste veya sözlük değil ({}); `çıkar` diyemem.",
                                self.vars[id.0 as usize].name,
                                diger.ad()
                            ),
                        ));
                        None
                    }
                }
            }
            StmtKind::ListRemoveAt { target, index } => {
                let idx = self.expr(index);
                let id = self.resolve_word_ref(target, &[Some(Case::Genitive)], "çıkar", true)?;
                if !self.ensure_mutable(id, s.span, "eleman çıkarma") {
                    return None;
                }
                self.require_list(id, s.span, "çıkar")?;
                if idx.ty != Ty::Tam && idx.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0329",
                        index.span,
                        format!(
                            "Liste sırası tam sayı olmalı ama burada {} var.",
                            idx.ty.ad()
                        ),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::ListRemoveAt {
                        target: id,
                        index: idx,
                    },
                    span: s.span,
                })
            }
            StmtKind::ListSetAt {
                target,
                index,
                value,
            } => {
                let idx = self.expr(index);
                let val = self.expr(value);
                let id =
                    self.resolve_word_ref(target, &[Some(Case::Genitive)], "elemanı olsun", true)?;
                if !self.ensure_mutable(id, s.span, "eleman güncelleme") {
                    return None;
                }
                self.require_list(id, s.span, "elemanı")?;
                if idx.ty != Ty::Tam && idx.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0329",
                        index.span,
                        format!(
                            "Liste sırası tam sayı olmalı ama burada {} var.",
                            idx.ty.ad()
                        ),
                    ));
                }
                self.unify_list_elem(id, &val.ty, value.span);
                Some(TStmt {
                    kind: TStmtKind::ListSetAt {
                        target: id,
                        index: idx,
                        value: val,
                    },
                    span: s.span,
                })
            }
            StmtKind::IndexAssign {
                target,
                index,
                value,
            } => {
                let idx = self.expr(index);
                let val = self.expr(value);
                let Some(b) = self.lookup(&target.key) else {
                    self.undefined(target, true);
                    return None;
                };
                let id = b.id;
                if !self.ensure_mutable(id, s.span, "dizin/anahtar güncelleme") {
                    return None;
                }
                match self.vars[id.0 as usize].ty.clone() {
                    Ty::Liste(_) => {
                        if idx.ty != Ty::Tam && idx.ty != Ty::Hata {
                            self.diags.push(terr(
                                "K0329",
                                index.span,
                                format!(
                                    "Liste sırası tam sayı olmalı ama burada {} var.",
                                    idx.ty.ad()
                                ),
                            ));
                        }
                        self.unify_list_elem(id, &val.ty, value.span);
                        Some(TStmt {
                            kind: TStmtKind::ListSetAt {
                                target: id,
                                index: idx,
                                value: val,
                            },
                            span: s.span,
                        })
                    }
                    Ty::Sozluk(_, _) => {
                        self.unify_dict_key(id, &idx.ty, index.span);
                        self.unify_dict_val(id, &val.ty, value.span);
                        Some(TStmt {
                            kind: TStmtKind::DictSet {
                                target: id,
                                key: idx,
                                value: val,
                            },
                            span: s.span,
                        })
                    }
                    Ty::Json => {
                        if idx.ty != Ty::Metin && idx.ty != Ty::Hata {
                            self.diags.push(terr(
                                "K0355",
                                index.span,
                                format!(
                                    "JSON alan adı metin olmalı ama burada {} var.",
                                    idx.ty.ad()
                                ),
                            ));
                        }
                        if !matches!(
                            val.ty,
                            Ty::Tam | Ty::Ondalik | Ty::Mantik | Ty::Metin | Ty::Json | Ty::Hata
                        ) {
                            self.diags.push(terr(
                                "K0355",
                                value.span,
                                format!("JSON alanına {} atanamaz.", val.ty.ad()),
                            ));
                        }
                        Some(TStmt {
                            kind: TStmtKind::JsonSetField {
                                target: id,
                                key: idx,
                                value: val,
                            },
                            span: s.span,
                        })
                    }
                    Ty::Hata => None,
                    diger => {
                        self.diags.push(terr(
                            "K0326",
                            s.span,
                            format!(
                                "`{}` bir liste veya sözlük değil ({}); `[]` ile atama yapamam.",
                                self.vars[id.0 as usize].name,
                                diger.ad()
                            ),
                        ));
                        None
                    }
                }
            }
            StmtKind::ListSort { target, descending } => {
                let id =
                    self.resolve_word_ref(target, &[Some(Case::Accusative)], "sırala", true)?;
                if !self.ensure_mutable(id, s.span, "sıralama") {
                    return None;
                }
                let ic = self.require_list(id, s.span, "sırala")?;
                if matches!(ic, Ty::Liste(_)) {
                    self.diags.push(terr(
                        "K0330",
                        s.span,
                        "İç içe listeler doğrudan sıralanamaz.",
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::ListSort {
                        target: id,
                        descending: *descending,
                    },
                    span: s.span,
                })
            }
            StmtKind::ListClear { target } => {
                let id =
                    self.resolve_word_ref(target, &[Some(Case::Accusative)], "boşalt", true)?;
                if !self.ensure_mutable(id, s.span, "boşaltma") {
                    return None;
                }
                self.require_list(id, s.span, "boşalt")?;
                Some(TStmt {
                    kind: TStmtKind::ListClear { target: id },
                    span: s.span,
                })
            }
            StmtKind::ForEach {
                container,
                var,
                val_var,
                body,
            } => {
                let cid =
                    self.resolve_word_ref(container, &[Some(Case::Genitive)], "her birini", false)?;
                match (self.vars[cid.0 as usize].ty.clone(), val_var) {
                    (Ty::Liste(elem_ty), None) => {
                        if *elem_ty == Ty::Bilinmeyen {
                            self.diags.push(terr(
                                "K0325",
                                s.span,
                                format!(
                                    "`{}` listesinin eleman türü henüz belli değil; dolaşmadan önce en az bir eleman eklemelisin.",
                                    self.vars[cid.0 as usize].name
                                ),
                            ));
                            return None;
                        }
                        if let Some(b) = self.lookup(&var.key) {
                            let line = self.line_of(b.def_span);
                            self.diags.push(err(
                                "K0303",
                                var.span,
                                format!(
                                    "`{}` zaten var ({line}. satırda tanımlamıştın). Döngü değişkeni olarak başka bir ad seç.",
                                    self.vars[b.id.0 as usize].name
                                ),
                            ));
                            return None;
                        }
                        let vid = VarId(self.vars.len() as u32);
                        self.vars.push(VarInfo {
                            name: var.text.clone(),
                            ty: *elem_ty,
                            readonly: true,
                            is_const: false,
                        });
                        self.scopes.push(HashMap::new());
                        self.scopes.last_mut().unwrap().insert(
                            var.key.clone(),
                            Binding {
                                id: vid,
                                def_span: var.span,
                            },
                        );
                        self.loop_depth += 1;
                        let tbody = self.block_stmts(body, false);
                        self.loop_depth -= 1;
                        let popped = self.scopes.pop().unwrap();
                        for (k, b) in popped {
                            self.dead
                                .insert(k, (self.vars[b.id.0 as usize].name.clone(), b.def_span));
                        }
                        Some(TStmt {
                            kind: TStmtKind::ForEach {
                                container: cid,
                                var: vid,
                                body: tbody,
                            },
                            span: s.span,
                        })
                    }
                    (Ty::Sozluk(k_ty, v_ty), Some(vv)) => {
                        if *k_ty == Ty::Bilinmeyen || *v_ty == Ty::Bilinmeyen {
                            self.diags.push(terr(
                                "K0325",
                                s.span,
                                format!(
                                    "`{}` sözlüğünün türleri henüz belli değil; dolaşmadan önce en az bir kayıt eklemelisin.",
                                    self.vars[cid.0 as usize].name
                                ),
                            ));
                            return None;
                        }
                        if var.key == vv.key {
                            self.diags.push(err(
                                "K0303",
                                vv.span,
                                "Anahtar ve değer değişkenleri aynı ada sahip olamaz.",
                            ));
                            return None;
                        }
                        for dvar in [var, vv] {
                            if let Some(b) = self.lookup(&dvar.key) {
                                let line = self.line_of(b.def_span);
                                self.diags.push(err(
                                    "K0303",
                                    dvar.span,
                                    format!(
                                        "`{}` zaten var ({line}. satırda tanımlamıştın).",
                                        self.vars[b.id.0 as usize].name
                                    ),
                                ));
                                return None;
                            }
                        }
                        let kid = VarId(self.vars.len() as u32);
                        self.vars.push(VarInfo {
                            name: var.text.clone(),
                            ty: *k_ty,
                            readonly: true,
                            is_const: false,
                        });
                        let vid = VarId(self.vars.len() as u32);
                        self.vars.push(VarInfo {
                            name: vv.text.clone(),
                            ty: *v_ty,
                            readonly: true,
                            is_const: false,
                        });
                        self.scopes.push(HashMap::new());
                        let sc = self.scopes.last_mut().unwrap();
                        sc.insert(
                            var.key.clone(),
                            Binding {
                                id: kid,
                                def_span: var.span,
                            },
                        );
                        sc.insert(
                            vv.key.clone(),
                            Binding {
                                id: vid,
                                def_span: vv.span,
                            },
                        );
                        self.loop_depth += 1;
                        let tbody = self.block_stmts(body, false);
                        self.loop_depth -= 1;
                        let popped = self.scopes.pop().unwrap();
                        for (k, b) in popped {
                            self.dead
                                .insert(k, (self.vars[b.id.0 as usize].name.clone(), b.def_span));
                        }
                        Some(TStmt {
                            kind: TStmtKind::DictForEach {
                                container: cid,
                                key_var: kid,
                                val_var: vid,
                                body: tbody,
                            },
                            span: s.span,
                        })
                    }
                    (Ty::Liste(_), Some(_)) => {
                        self.diags.push(terr("K0326", s.span, "Liste dolaşımında tek değişken yazılır: `her birini x olarak aklında tut:`."));
                        None
                    }
                    (Ty::Sozluk(_, _), None) => {
                        self.diags.push(terr("K0326", s.span, "Sözlük dolaşımında iki değişken yazılır: `her birini anahtar ve değer olarak aklında tut:`."));
                        None
                    }
                    (Ty::Hata, _) => None,
                    (diger, _) => {
                        self.diags.push(terr(
                            "K0326",
                            s.span,
                            format!(
                                "`{}` bir liste veya sözlük değil ({}); dolaşılamaz.",
                                self.vars[cid.0 as usize].name,
                                diger.ad()
                            ),
                        ));
                        None
                    }
                }
            }
            StmtKind::If { arms, otherwise } => {
                let mut t_arms = Vec::new();
                for arm in arms {
                    let c = self.expr(&arm.cond);
                    if c.ty != Ty::Mantik && c.ty != Ty::Hata {
                        self.diags.push(terr(
                            "K0311",
                            arm.cond.span,
                            format!(
                                "Koşul doğru ya da yanlış olmalı ama burada {} var.",
                                c.ty.ad()
                            ),
                        ));
                    }
                    let body = self.block_stmts(&arm.body, true);
                    t_arms.push((c, body));
                }
                let otherwise = otherwise.as_ref().map(|b| self.block_stmts(b, true));
                Some(TStmt {
                    kind: TStmtKind::If {
                        arms: t_arms,
                        otherwise,
                    },
                    span: s.span,
                })
            }
            StmtKind::Match { scrutinee, arms } => self.check_match_stmt(scrutinee, arms, s.span),
            StmtKind::RepeatCount { count, body } => {
                let c = self.expr(count);
                if c.ty != Ty::Tam && c.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0320",
                        count.span,
                        format!(
                            "Tekrar sayısı bir tam sayı olmalı ama burada {} var.",
                            c.ty.ad()
                        ),
                    ));
                }
                self.loop_depth += 1;
                let tbody = self.block_stmts(body, true);
                self.loop_depth -= 1;
                Some(TStmt {
                    kind: TStmtKind::RepeatCount {
                        count: c,
                        body: tbody,
                    },
                    span: s.span,
                })
            }
            StmtKind::RepeatWhile { cond, body } => {
                let c = self.expr(cond);
                if c.ty != Ty::Mantik && c.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0311",
                        cond.span,
                        format!(
                            "Koşul doğru ya da yanlış olmalı ama burada {} var.",
                            c.ty.ad()
                        ),
                    ));
                }
                self.loop_depth += 1;
                let tbody = self.block_stmts(body, true);
                self.loop_depth -= 1;
                Some(TStmt {
                    kind: TStmtKind::RepeatWhile {
                        cond: c,
                        body: tbody,
                    },
                    span: s.span,
                })
            }
            StmtKind::Break => {
                if self.loop_depth == 0 {
                    self.diags.push(err(
                        "K0321",
                        s.span,
                        "`döngüden çık.` yalnızca bir tekrar (`kere`, `olduğu sürece`, `her birini`) bloğunun içinde kullanılabilir.",
                    ));
                    return None;
                }
                Some(TStmt {
                    kind: TStmtKind::Break,
                    span: s.span,
                })
            }
            StmtKind::Continue => {
                if self.loop_depth == 0 {
                    self.diags.push(err(
                        "K0321",
                        s.span,
                        "`sonrakine geç.` yalnızca bir tekrar (`kere`, `olduğu sürece`, `her birini`) bloğunun içinde kullanılabilir.",
                    ));
                    return None;
                }
                Some(TStmt {
                    kind: TStmtKind::Continue,
                    span: s.span,
                })
            }
            StmtKind::Ask {
                prompt,
                target,
                kind,
            } => {
                let pr = self.expr(prompt);
                if pr.ty != Ty::Metin && pr.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0332",
                        prompt.span,
                        format!(
                            "`diye sor` öncesindeki soru bir metin olmalı ama burada {} var.",
                            pr.ty.ad()
                        ),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Cevabı yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let ty = match kind {
                    AskKind::Metin => Ty::Metin,
                    AskKind::Tam => Ty::Tam,
                    AskKind::Ondalik => Ty::Ondalik,
                    AskKind::Mantik => Ty::Mantik,
                };
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::Ask {
                        prompt: pr,
                        target: id,
                        var_name: target.text.clone(),
                        kind: *kind,
                    },
                    span: s.span,
                })
            }
            StmtKind::FuncDef { name, .. } => {
                self.diags.push(err(
                    "K0341",
                    name.span,
                    "İş tanımları yalnızca programın en dış düzeyinde yapılabilir.",
                ));
                None
            }
            StmtKind::Return(opt_e) => {
                if self.in_func_idx.is_none() {
                    self.diags.push(err(
                        "K0346",
                        s.span,
                        "`geri ver` / `işten çık` yalnızca bir iş tanımının içinde kullanılabilir.",
                    ));
                    return None;
                }
                match opt_e {
                    None => {
                        if let Some(ref rt) = self.cur_ret {
                            self.diags.push(terr(
                                "K0343",
                                s.span,
                                format!(
                                    "Bu iş {} geri veriyor; başka bir yoldan boş dönemez.",
                                    rt.ad()
                                ),
                            ));
                        }
                        self.seen_void_ret = true;
                        Some(TStmt {
                            kind: TStmtKind::Return(None),
                            span: s.span,
                        })
                    }
                    Some(e) => {
                        let te = self.expr(e);
                        if te.ty == Ty::Hata {
                            return None;
                        }
                        if self.seen_void_ret {
                            self.diags.push(terr(
                                "K0343",
                                s.span,
                                "Bu işin bir yolu boş dönüyor (`işten çık.`), buradan değer döndüremezsin.",
                            ));
                        }
                        match &self.cur_ret {
                            None => {
                                self.cur_ret = Some(te.ty.clone());
                                if let Some(idx) = self.in_func_idx
                                    && let Some(st) = self.reg.states.get_mut(idx)
                                {
                                    *st = InstState::Checking(Some(te.ty.clone()));
                                }
                            }
                            Some(prev) if *prev != te.ty => {
                                self.diags.push(terr(
                                    "K0343",
                                    e.span,
                                    format!(
                                        "Bu iş daha önce {} geri veriyordu; buradan {} döndüremezsin.",
                                        prev.ad(),
                                        te.ty.ad()
                                    ),
                                ));
                            }
                            _ => {}
                        }
                        Some(TStmt {
                            kind: TStmtKind::Return(Some(te)),
                            span: s.span,
                        })
                    }
                }
            }
            StmtKind::ListFilter {
                target,
                pred,
                result_var,
            } => self.check_list_filter(target, pred, result_var, s.span),
            StmtKind::ListMap {
                target,
                mapper,
                result_var,
            } => self.check_list_map(target, mapper, result_var, s.span),
            StmtKind::ListFold {
                target,
                init,
                folder,
                result_var,
            } => self.check_list_fold(target, init, folder, result_var, s.span),
            StmtKind::FuncCall {
                module,
                name,
                type_args,
                args,
                result_into,
            } => {
                if module.is_none()
                    && let Some(callee_expr) =
                        self.lookup_closure_var_for_call(&name.key, name.span)
                {
                    if !type_args.is_empty() {
                        self.diags.push(err(
                            "K0388",
                            name.span,
                            format!(
                                "`{}` bir kapama değişkenidir; tür argümanı almaz.",
                                name.text
                            ),
                        ));
                        return None;
                    }
                    let Ty::Is { params, ret } = callee_expr.ty.clone() else {
                        self.diags.push(terr(
                            "K0309",
                            name.span,
                            format!("`{}` bir iş değil; çağrılamaz.", name.text),
                        ));
                        return None;
                    };
                    if args.len() != params.len() {
                        self.diags.push(terr(
                            "K0345",
                            name.span,
                            format!(
                                "`{}` işine {} değer verdin ama bu iş {} değer alıyor.",
                                name.text,
                                args.len(),
                                params.len()
                            ),
                        ));
                        return None;
                    }
                    let mut t_args = Vec::with_capacity(args.len());
                    for (i, a) in args.iter().enumerate() {
                        let ta = self.check_closure_arg(a, &params[i]);
                        if ta.ty == Ty::Hata {
                            return None;
                        }
                        if ta.ty != params[i] {
                            self.diags.push(terr(
                                "K0346",
                                a.span,
                                format!(
                                    "`{}` işinin {}. parametresi {} olmalı ama {} verdin.",
                                    name.text,
                                    i + 1,
                                    params[i].ad(),
                                    ta.ty.ad()
                                ),
                            ));
                            return None;
                        }
                        t_args.push(ta);
                    }
                    let res_vid = match (result_into, &ret) {
                        (Some(rv), Some(rt)) => {
                            if let Some(prev) = self.lookup(&rv.key) {
                                let line = self.line_of(prev.def_span);
                                let shown = self.vars[prev.id.0 as usize].name.clone();
                                self.diags.push(err(
                                    "K0304",
                                    rv.span,
                                    format!(
                                        "`{shown}` zaten var ({line}. satırda tanımlamıştın). Başka bir ad kullan."
                                    ),
                                ));
                                return None;
                            }
                            let vid = VarId(self.vars.len() as u32);
                            self.vars.push(VarInfo {
                                name: rv.text.clone(),
                                ty: (**rt).clone(),
                                readonly: false,
                                is_const: false,
                            });
                            self.scopes.last_mut().expect("kapsam").insert(
                                rv.key.clone(),
                                Binding {
                                    id: vid,
                                    def_span: rv.span,
                                },
                            );
                            Some(vid)
                        }
                        (Some(rv), None) => {
                            self.diags.push(err(
                                "K0347",
                                rv.span,
                                format!("`{}` işi bir değer döndürmüyor.", name.text),
                            ));
                            return None;
                        }
                        (None, _) => None,
                    };
                    return Some(TStmt {
                        kind: TStmtKind::CallIndirect {
                            callee: callee_expr,
                            params,
                            ret: ret.map(|b| *b),
                            args: t_args,
                            result_into: res_vid,
                        },
                        span: s.span,
                    });
                }
                let mut t_args = Vec::with_capacity(args.len());
                let mut arg_tys = Vec::with_capacity(args.len());
                for a in args {
                    let ta = self.expr(a);
                    if ta.ty == Ty::Hata {
                        return None;
                    }
                    arg_tys.push(ta.ty.clone());
                    t_args.push(ta);
                }
                let global_key = if let Some(m_id) = module {
                    let ms = &self.reg.mod_scopes[self.cur_mod];
                    let Some(&target_idx) = ms.imported.get(&m_id.key) else {
                        self.diags.push(err(
                            "K0361",
                            m_id.span,
                            format!("`{}` kütüphanesi bu dosyada kullanılmamış.", m_id.text),
                        ));
                        return None;
                    };
                    let target_ms = &self.reg.mod_scopes[target_idx];
                    if let Some(gk) = target_ms.exported_funcs.get(&name.key) {
                        gk.clone()
                    } else if target_ms.local_funcs.contains_key(&name.key) {
                        self.diags.push(err(
                            "K0365",
                            name.span,
                            format!(
                                "`{}` kütüphanesindeki `{}` işi dışarıya açılmamış.",
                                m_id.text, name.text
                            ),
                        ));
                        return None;
                    } else {
                        self.diags.push(err(
                            "K0344",
                            name.span,
                            format!(
                                "`{}` kütüphanesinde `{}` diye bir iş bulamadım.",
                                m_id.text, name.text
                            ),
                        ));
                        return None;
                    }
                } else {
                    let Some(gk) = self.reg.mod_scopes[self.cur_mod]
                        .local_funcs
                        .get(&name.key)
                        .cloned()
                    else {
                        self.diags.push(err(
                            "K0344",
                            name.span,
                            format!("`{}` diye bir iş bulamadım.", name.text),
                        ));
                        return None;
                    };
                    gk
                };
                let Some(def) = self.reg.defs.get(&global_key).cloned() else {
                    self.diags.push(err(
                        "K0344",
                        name.span,
                        format!("`{}` diye bir iş bulamadım.", name.text),
                    ));
                    return None;
                };
                if def.params.len() != arg_tys.len() {
                    let p_names: Vec<&str> =
                        def.params.iter().map(|p| p.name.text.as_str()).collect();
                    self.diags.push(err(
                        "K0345",
                        s.span,
                        format!(
                            "`{}` işine {} değer verdin ama bu iş {} değer alıyor ({}).",
                            def.name.text,
                            arg_tys.len(),
                            def.params.len(),
                            p_names.join(", ")
                        ),
                    ));
                    return None;
                }
                let concrete_type_args =
                    self.resolve_func_type_args(&def, type_args, &arg_tys, s.span)?;
                let (func_idx, ret_ty) =
                    self.instantiate_func(&def, &concrete_type_args, &arg_tys, s.span)?;
                let res_var = if let Some(res_id) = result_into {
                    let Some(rty) = ret_ty else {
                        self.diags.push(terr(
                            "K0342",
                            res_id.span,
                            format!(
                                "`{}` işi bir değer geri vermiyor; sonucunu `{}` olarak tutamazsın.",
                                def.name.text, res_id.text
                            ),
                        ));
                        return None;
                    };
                    if let Some(b) = self.lookup(&res_id.key) {
                        let line = self.line_of(b.def_span);
                        let shown = self.vars[b.id.0 as usize].name.clone();
                        self.diags.push(err(
                            "K0303",
                            res_id.span,
                            format!(
                                "`{shown}` zaten var ({line}. satırda tanımlamıştın). Sonucu yeni bir değişkende tut."
                            ),
                        ));
                        return None;
                    }
                    let id = VarId(self.vars.len() as u32);
                    self.vars.push(VarInfo {
                        name: res_id.text.clone(),
                        ty: rty,
                        readonly: false,
                        is_const: false,
                    });
                    self.scopes.last_mut().unwrap().insert(
                        res_id.key.clone(),
                        Binding {
                            id,
                            def_span: res_id.span,
                        },
                    );
                    self.dead.remove(&res_id.key);
                    Some(id)
                } else {
                    None
                };
                Some(TStmt {
                    kind: TStmtKind::FuncCall {
                        func_idx: func_idx as u32,
                        args: t_args,
                        result_into: res_var,
                    },
                    span: s.span,
                })
            }
            StmtKind::Try {
                try_body,
                err_var,
                catch_body,
            } => {
                let tbody = self.block_stmts(try_body, true);
                if let Some(b) = self.lookup(&err_var.key) {
                    let line = self.line_of(b.def_span);
                    self.diags.push(err(
                        "K0303",
                        err_var.span,
                        format!(
                            "`{}` zaten var ({line}. satırda tanımlamıştın). Hata değişkeni için başka bir ad seç.",
                            self.vars[b.id.0 as usize].name
                        ),
                    ));
                    return None;
                }
                let eid = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: err_var.text.clone(),
                    ty: Ty::Metin,
                    readonly: true,
                    is_const: false,
                });
                self.scopes.push(HashMap::new());
                self.scopes.last_mut().unwrap().insert(
                    err_var.key.clone(),
                    Binding {
                        id: eid,
                        def_span: err_var.span,
                    },
                );
                let cbody = self.block_stmts(catch_body, false);
                let popped = self.scopes.pop().unwrap();
                for (k, b) in popped {
                    self.dead
                        .insert(k, (self.vars[b.id.0 as usize].name.clone(), b.def_span));
                }
                Some(TStmt {
                    kind: TStmtKind::Try {
                        try_body: tbody,
                        err_var: eid,
                        catch_body: cbody,
                    },
                    span: s.span,
                })
            }
            StmtKind::FileRead { path, target } => {
                let p = self.expr(path);
                if p.ty != Ty::Metin && p.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0351",
                        path.span,
                        format!("Dosya yolu bir metin olmalı ama burada {} var.", p.ty.ad()),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Dosya içeriğini yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::Metin,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::FileRead {
                        path: p,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::FileWrite {
                content,
                path,
                append,
            } => {
                let p = self.expr(path);
                if p.ty != Ty::Metin && p.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0351",
                        path.span,
                        format!("Dosya yolu bir metin olmalı ama burada {} var.", p.ty.ad()),
                    ));
                }
                let id = self.resolve_word_ref(
                    content,
                    &[Some(Case::Accusative), None],
                    if *append { "ekle" } else { "yaz" },
                    true,
                )?;
                let cty = &self.vars[id.0 as usize].ty;
                if *cty != Ty::Metin && *cty != Ty::Hata {
                    self.diags.push(terr(
                        "K0352",
                        s.span,
                        format!(
                            "Dosyaya yazılacak değişken bir metin olmalı ama `{}` türü {}.",
                            self.vars[id.0 as usize].name,
                            cty.ad()
                        ),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::FileWrite {
                        content: id,
                        path: p,
                        append: *append,
                    },
                    span: s.span,
                })
            }
            StmtKind::PathDelete { path, is_dir } => {
                let p = self.expr(path);
                if p.ty != Ty::Metin && p.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0351",
                        path.span,
                        format!("Yol bir metin olmalı ama burada {} var.", p.ty.ad()),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::PathDelete {
                        path: p,
                        is_dir: *is_dir,
                    },
                    span: s.span,
                })
            }
            StmtKind::FileCopy { src, dst } => {
                let s_ex = self.expr(src);
                let d_ex = self.expr(dst);
                if s_ex.ty != Ty::Metin && s_ex.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0351",
                        src.span,
                        format!(
                            "Kaynak dosya yolu bir metin olmalı ama burada {} var.",
                            s_ex.ty.ad()
                        ),
                    ));
                }
                if d_ex.ty != Ty::Metin && d_ex.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0351",
                        dst.span,
                        format!(
                            "Hedef dosya yolu bir metin olmalı ama burada {} var.",
                            d_ex.ty.ad()
                        ),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::FileCopy {
                        src: s_ex,
                        dst: d_ex,
                    },
                    span: s.span,
                })
            }
            StmtKind::FileRename { old, new } => {
                let o_ex = self.expr(old);
                let n_ex = self.expr(new);
                if o_ex.ty != Ty::Metin && o_ex.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0351",
                        old.span,
                        format!("Eski yol bir metin olmalı ama burada {} var.", o_ex.ty.ad()),
                    ));
                }
                if n_ex.ty != Ty::Metin && n_ex.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0351",
                        new.span,
                        format!("Yeni yol bir metin olmalı ama burada {} var.", n_ex.ty.ad()),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::FileRename {
                        old: o_ex,
                        new: n_ex,
                    },
                    span: s.span,
                })
            }
            StmtKind::DirCreate { path } => {
                let p = self.expr(path);
                if p.ty != Ty::Metin && p.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0351",
                        path.span,
                        format!("Klasör yolu bir metin olmalı ama burada {} var.", p.ty.ad()),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::DirCreate { path: p },
                    span: s.span,
                })
            }
            StmtKind::DirList { path, target } => {
                let p = self.expr(path);
                if p.ty != Ty::Metin && p.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0351",
                        path.span,
                        format!("Klasör yolu bir metin olmalı ama burada {} var.", p.ty.ad()),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Klasör listesini yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::Liste(Box::new(Ty::Metin)),
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::DirList {
                        path: p,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::TextTransform { target, kind } => {
                let cases = match kind {
                    TextTransformKind::Trim => vec![Some(Case::Genitive), None],
                    TextTransformKind::Upper | TextTransformKind::Lower => {
                        vec![Some(Case::Accusative), None]
                    }
                };
                let id = self.resolve_word_ref(target, &cases, "metin işlemi", true)?;
                let ty = &self.vars[id.0 as usize].ty;
                if *ty != Ty::Metin && *ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        s.span,
                        format!(
                            "Bu metin işlemi yalnızca metin değişkenlerinde yapılır ama `{}` türü {}.",
                            self.vars[id.0 as usize].name,
                            ty.ad()
                        ),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::TextTransform {
                        target: id,
                        kind: *kind,
                    },
                    span: s.span,
                })
            }
            StmtKind::TextReplace { target, old, new } => {
                let id = self.resolve_word_ref(target, &[None], "metin değiştirme", true)?;
                let ty = &self.vars[id.0 as usize].ty;
                if *ty != Ty::Metin && *ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        s.span,
                        format!(
                            "Metin değiştirme yalnızca metin değişkenlerinde yapılır ama `{}` türü {}.",
                            self.vars[id.0 as usize].name,
                            ty.ad()
                        ),
                    ));
                }
                let o = self.expr(old);
                let n = self.expr(new);
                if o.ty != Ty::Metin && o.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        old.span,
                        format!("Aranan parça metin olmalı ama burada {} var.", o.ty.ad()),
                    ));
                }
                if n.ty != Ty::Metin && n.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        new.span,
                        format!("Yeni parça metin olmalı ama burada {} var.", n.ty.ad()),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::TextReplace {
                        target: id,
                        old: o,
                        new: n,
                    },
                    span: s.span,
                })
            }
            StmtKind::TextSplit {
                target,
                sep,
                result,
            } => {
                let id = self.resolve_word_ref(
                    target,
                    &[Some(Case::Accusative), None],
                    "metin bölme",
                    false,
                )?;
                let ty = &self.vars[id.0 as usize].ty;
                if *ty != Ty::Metin && *ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        s.span,
                        format!(
                            "Metin bölme yalnızca metin değişkenlerinde yapılır ama `{}` türü {}.",
                            self.vars[id.0 as usize].name,
                            ty.ad()
                        ),
                    ));
                }
                let sp_ex = self.expr(sep);
                if sp_ex.ty != Ty::Metin && sp_ex.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        sep.span,
                        format!(
                            "Bölme ayracı metin olmalı ama burada {} var.",
                            sp_ex.ty.ad()
                        ),
                    ));
                }
                if let Some(b) = self.lookup(&result.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        result.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Bölünen parçaları yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let res_id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: result.text.clone(),
                    ty: Ty::Liste(Box::new(Ty::Metin)),
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    result.key.clone(),
                    Binding {
                        id: res_id,
                        def_span: result.span,
                    },
                );
                self.dead.remove(&result.key);
                Some(TStmt {
                    kind: TStmtKind::TextSplit {
                        target: id,
                        sep: sp_ex,
                        result: res_id,
                    },
                    span: s.span,
                })
            }
            StmtKind::NowTime { kind, target } => {
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Zaman bilgisini yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::Metin,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::NowTime {
                        kind: *kind,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::TimeAdd {
                target,
                amount,
                is_hours,
                result,
            } => {
                let id = self.resolve_word_ref(
                    target,
                    &[Some(Case::Dative), None],
                    "zaman ekleme",
                    false,
                )?;
                let ty = &self.vars[id.0 as usize].ty;
                if *ty != Ty::Metin && *ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0354",
                        s.span,
                        format!(
                            "Tarih veya saat değeri metin olmalı ama `{}` türü {}.",
                            self.vars[id.0 as usize].name,
                            ty.ad()
                        ),
                    ));
                }
                let amt = self.expr(amount);
                if amt.ty != Ty::Tam && amt.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0354",
                        amount.span,
                        format!(
                            "Eklenecek gün/saat tam sayı olmalı ama burada {} var.",
                            amt.ty.ad()
                        ),
                    ));
                }
                if let Some(b) = self.lookup(&result.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        result.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Sonucu yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let res_id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: result.text.clone(),
                    ty: Ty::Metin,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    result.key.clone(),
                    Binding {
                        id: res_id,
                        def_span: result.span,
                    },
                );
                self.dead.remove(&result.key);
                Some(TStmt {
                    kind: TStmtKind::TimeAdd {
                        target: id,
                        amount: amt,
                        is_hours: *is_hours,
                        result: res_id,
                    },
                    span: s.span,
                })
            }
            StmtKind::DateDiff { t1, t2, result } => {
                let e1 = self.expr(t1);
                let e2 = self.expr(t2);
                if e1.ty != Ty::Metin && e1.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0354",
                        t1.span,
                        format!("Tarih metin olmalı ama burada {} var.", e1.ty.ad()),
                    ));
                }
                if e2.ty != Ty::Metin && e2.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0354",
                        t2.span,
                        format!("Tarih metin olmalı ama burada {} var.", e2.ty.ad()),
                    ));
                }
                if let Some(b) = self.lookup(&result.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        result.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Farkı yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let res_id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: result.text.clone(),
                    ty: Ty::Tam,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    result.key.clone(),
                    Binding {
                        id: res_id,
                        def_span: result.span,
                    },
                );
                self.dead.remove(&result.key);
                Some(TStmt {
                    kind: TStmtKind::DateDiff {
                        t1: e1,
                        t2: e2,
                        result: res_id,
                    },
                    span: s.span,
                })
            }
            StmtKind::JsonParse { text, target } => {
                let tx = self.expr(text);
                if tx.ty != Ty::Metin && tx.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0355",
                        text.span,
                        format!(
                            "JSON olarak çözülecek değer metin olmalı ama burada {} var.",
                            tx.ty.ad()
                        ),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). JSON verisini yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::Json,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::JsonParse {
                        text: tx,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::JsonStringify { json, target } => {
                let jid = self.resolve_word_ref(
                    json,
                    &[Some(Case::Accusative), None],
                    "metne çevir",
                    false,
                )?;
                if self.vars[jid.0 as usize].ty != Ty::Json
                    && self.vars[jid.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0355",
                        s.span,
                        format!(
                            "`{}` bir JSON değil ({}); `metne çevir` yalnızca JSON için kullanılır.",
                            self.vars[jid.0 as usize].name,
                            self.vars[jid.0 as usize].ty.ad()
                        ),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Metni yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::Metin,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::JsonStringify {
                        json: jid,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::HttpRequest {
                method,
                url,
                body,
                is_json,
                target,
            } => {
                let u = self.expr(url);
                if u.ty != Ty::Metin && u.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0356",
                        url.span,
                        format!("HTTP adresi metin olmalı ama burada {} var.", u.ty.ad()),
                    ));
                }
                let b = body.as_ref().map(|e| self.expr(e));
                if let Some(ref bx) = b
                    && bx.ty != Ty::Metin
                    && bx.ty != Ty::Json
                    && bx.ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0356",
                        s.span,
                        format!(
                            "HTTP istek gövdesi metin veya JSON olmalı ama burada {} var.",
                            bx.ty.ad()
                        ),
                    ));
                }
                let body_is_json = *is_json || b.as_ref().is_some_and(|x| x.ty == Ty::Json);
                if let Some(b_ex) = self.lookup(&target.key) {
                    let line = self.line_of(b_ex.def_span);
                    let shown = self.vars[b_ex.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Yanıtı yeni bir değişkende tut."
                        ),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::HttpResp,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::HttpRequest {
                        method: method.clone(),
                        url: u,
                        body: b,
                        is_json: body_is_json,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::HttpRespField {
                resp,
                is_status,
                target,
            } => {
                let rid = self.resolve_word_ref(
                    resp,
                    &[Some(Case::Genitive), None],
                    "HTTP yanıtı",
                    false,
                )?;
                if self.vars[rid.0 as usize].ty != Ty::HttpResp
                    && self.vars[rid.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0356",
                        s.span,
                        format!(
                            "`{}` bir HTTP yanıtı değil ({}).",
                            self.vars[rid.0 as usize].name,
                            self.vars[rid.0 as usize].ty.ad()
                        ),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!("`{shown}` zaten var ({line}. satırda tanımlamıştın)."),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: if *is_status { Ty::Tam } else { Ty::Metin },
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::HttpRespField {
                        resp: rid,
                        is_status: *is_status,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::HttpServerNew => Some(TStmt {
                kind: TStmtKind::HttpServerNew,
                span: s.span,
            }),
            StmtKind::HttpRoute { method, path, body } => {
                let idx = self.reg.funcs.len();
                self.reg.states.push(InstState::Done(None));
                self.reg.funcs.push(None);
                let mut sub = Checker {
                    sm: self.sm,
                    reg: self.reg,
                    cur_mod: self.cur_mod,
                    vars: vec![VarInfo {
                        name: "__istek".to_string(),
                        ty: Ty::Tam,
                        readonly: true,
                        is_const: false,
                    }],
                    scopes: vec![HashMap::new()],
                    dead: HashMap::new(),
                    loop_depth: 0,
                    in_func_idx: Some(idx),
                    in_http_route: true,
                    cur_ret: None,
                    seen_void_ret: false,
                    enclosing_visible: HashMap::new(),
                    capture_by_key: HashMap::new(),
                    captures_out: Vec::new(),
                    capture_env_tys: Vec::new(),
                    materialized_captures: HashMap::new(),
                    materialized_inits: Vec::new(),
                    type_env: HashMap::new(),
                    diags: Vec::new(),
                };
                let tbody = sub.block_stmts(body, false);
                self.diags.extend(sub.diags);
                self.reg.funcs[idx] = Some(TFunc {
                    symbol_name: format!("__kadir_rota_{idx}"),
                    param_count: 1,
                    is_closure: false,
                    closure_env: Vec::new(),
                    vars: sub.vars,
                    ret: None,
                    body: tbody,
                });
                Some(TStmt {
                    kind: TStmtKind::HttpRoute {
                        method: method.clone(),
                        path: path.clone(),
                        handler_func_idx: idx as u32,
                    },
                    span: s.span,
                })
            }
            StmtKind::HttpReply { status, body } => {
                if !self.in_http_route {
                    self.diags.push(err(
                        "K0357",
                        s.span,
                        "`yanıtını gönder.` yalnızca bir web sunucusu rotası içinde kullanılabilir.",
                    ));
                }
                let st = status.as_ref().map(|e| self.expr(e));
                if let Some(ref sx) = st
                    && sx.ty != Ty::Tam
                    && sx.ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0357",
                        s.span,
                        format!(
                            "HTTP durum kodu tam sayı olmalı ama burada {} var.",
                            sx.ty.ad()
                        ),
                    ));
                }
                let bx = self.expr(body);
                if bx.ty != Ty::Metin && bx.ty != Ty::Json && bx.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0357",
                        body.span,
                        format!(
                            "HTTP yanıtı metin veya JSON olmalı ama burada {} var.",
                            bx.ty.ad()
                        ),
                    ));
                }
                let is_json = bx.ty == Ty::Json;
                Some(TStmt {
                    kind: TStmtKind::HttpReply {
                        status: st,
                        body: bx,
                        is_json,
                    },
                    span: s.span,
                })
            }
            StmtKind::HttpServe { port, port_out } => {
                let p = self.expr(port);
                if p.ty != Ty::Tam && p.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0357",
                        port.span,
                        format!(
                            "Kapı numarası tam sayı olmalı ama burada {} var.",
                            p.ty.ad()
                        ),
                    ));
                }
                let pout = if let Some(po) = port_out {
                    if let Some(b) = self.lookup(&po.key) {
                        let line = self.line_of(b.def_span);
                        let shown = self.vars[b.id.0 as usize].name.clone();
                        self.diags.push(err(
                            "K0303",
                            po.span,
                            format!("`{shown}` zaten var ({line}. satırda tanımlamıştın)."),
                        ));
                        return None;
                    }
                    let id = VarId(self.vars.len() as u32);
                    self.vars.push(VarInfo {
                        name: po.text.clone(),
                        ty: Ty::Tam,
                        readonly: false,
                        is_const: false,
                    });
                    self.scopes.last_mut().expect("kapsam").insert(
                        po.key.clone(),
                        Binding {
                            id,
                            def_span: po.span,
                        },
                    );
                    self.dead.remove(&po.key);
                    Some(id)
                } else {
                    None
                };
                Some(TStmt {
                    kind: TStmtKind::HttpServe {
                        port: p,
                        port_out: pout,
                    },
                    span: s.span,
                })
            }
            StmtKind::HttpServerStop => Some(TStmt {
                kind: TStmtKind::HttpServerStop,
                span: s.span,
            }),
            StmtKind::WsConnect { url, target } => {
                let u = self.expr(url);
                if u.ty != Ty::Metin && u.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0358",
                        url.span,
                        format!(
                            "WebSocket adresi metin olmalı ama burada {} var.",
                            u.ty.ad()
                        ),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!("`{shown}` zaten var ({line}. satırda tanımlamıştın)."),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::WsConn,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::WsConnect { url: u, target: id },
                    span: s.span,
                })
            }
            StmtKind::WsSend { conn, msg } => {
                let cid = self.resolve_word_ref(conn, &[None], "WebSocket gönder", false)?;
                if self.vars[cid.0 as usize].ty != Ty::WsConn
                    && self.vars[cid.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0358",
                        s.span,
                        format!(
                            "`{}` bir WebSocket bağlantısı değil.",
                            self.vars[cid.0 as usize].name
                        ),
                    ));
                }
                let m = self.expr(msg);
                if m.ty != Ty::Metin && m.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0358",
                        msg.span,
                        format!(
                            "WebSocket mesajı metin olmalı ama burada {} var.",
                            m.ty.ad()
                        ),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::WsSend { conn: cid, msg: m },
                    span: s.span,
                })
            }
            StmtKind::WsRecv { conn, target } => {
                let cid = self.resolve_word_ref(conn, &[None], "WebSocket al", false)?;
                if self.vars[cid.0 as usize].ty != Ty::WsConn
                    && self.vars[cid.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0358",
                        s.span,
                        format!(
                            "`{}` bir WebSocket bağlantısı değil.",
                            self.vars[cid.0 as usize].name
                        ),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!("`{shown}` zaten var ({line}. satırda tanımlamıştın)."),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::Metin,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::WsRecv {
                        conn: cid,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::WsClose { conn } => {
                let cid = self.resolve_word_ref(conn, &[None], "WebSocket kapat", false)?;
                if self.vars[cid.0 as usize].ty != Ty::WsConn
                    && self.vars[cid.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0358",
                        s.span,
                        format!(
                            "`{}` bir WebSocket bağlantısı değil.",
                            self.vars[cid.0 as usize].name
                        ),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::WsClose { conn: cid },
                    span: s.span,
                })
            }
            StmtKind::DbConnect { path, target } => {
                let p = self.expr(path);
                if p.ty != Ty::Metin && p.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0359",
                        path.span,
                        format!("Veritabanı yolu metin olmalı ama burada {} var.", p.ty.ad()),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!("`{shown}` zaten var ({line}. satırda tanımlamıştın)."),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::DbConn,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::DbConnect {
                        path: p,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::DbExec { db, sql, params } => {
                let did = self.resolve_word_ref(db, &[None], "veritabanı", false)?;
                if self.vars[did.0 as usize].ty != Ty::DbConn
                    && self.vars[did.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0359",
                        s.span,
                        format!(
                            "`{}` bir veritabanı bağlantısı değil.",
                            self.vars[did.0 as usize].name
                        ),
                    ));
                }
                let sq = self.expr(sql);
                if sq.ty != Ty::Metin && sq.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0359",
                        sql.span,
                        format!("SQL komutu metin olmalı ama burada {} var.", sq.ty.ad()),
                    ));
                }
                let pr = params.as_ref().map(|e| self.expr(e));
                if let Some(ref px) = pr
                    && !matches!(px.ty, Ty::Liste(_) | Ty::Hata)
                {
                    self.diags.push(terr(
                        "K0359",
                        s.span,
                        format!(
                            "SQL parametreleri liste olmalı ama burada {} var.",
                            px.ty.ad()
                        ),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::DbExec {
                        db: did,
                        sql: sq,
                        params: pr,
                    },
                    span: s.span,
                })
            }
            StmtKind::DbQuery {
                db,
                sql,
                params,
                target,
            } => {
                let did = self.resolve_word_ref(db, &[None], "veritabanı", false)?;
                if self.vars[did.0 as usize].ty != Ty::DbConn
                    && self.vars[did.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0359",
                        s.span,
                        format!(
                            "`{}` bir veritabanı bağlantısı değil.",
                            self.vars[did.0 as usize].name
                        ),
                    ));
                }
                let sq = self.expr(sql);
                if sq.ty != Ty::Metin && sq.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0359",
                        sql.span,
                        format!("SQL sorgusu metin olmalı ama burada {} var.", sq.ty.ad()),
                    ));
                }
                let pr = params.as_ref().map(|e| self.expr(e));
                if let Some(ref px) = pr
                    && !matches!(px.ty, Ty::Liste(_) | Ty::Hata)
                {
                    self.diags.push(terr(
                        "K0359",
                        s.span,
                        format!(
                            "SQL parametreleri liste olmalı ama burada {} var.",
                            px.ty.ad()
                        ),
                    ));
                }
                if let Some(b) = self.lookup(&target.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        target.span,
                        format!("`{shown}` zaten var ({line}. satırda tanımlamıştın)."),
                    ));
                    return None;
                }
                let id = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: target.text.clone(),
                    ty: Ty::Json,
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    target.key.clone(),
                    Binding {
                        id,
                        def_span: target.span,
                    },
                );
                self.dead.remove(&target.key);
                Some(TStmt {
                    kind: TStmtKind::DbQuery {
                        db: did,
                        sql: sq,
                        params: pr,
                        target: id,
                    },
                    span: s.span,
                })
            }
            StmtKind::DbTx { db, op } => {
                let did = self.resolve_word_ref(db, &[None], "veritabanı", false)?;
                if self.vars[did.0 as usize].ty != Ty::DbConn
                    && self.vars[did.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0359",
                        s.span,
                        format!(
                            "`{}` bir veritabanı bağlantısı değil.",
                            self.vars[did.0 as usize].name
                        ),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::DbTx { db: did, op: *op },
                    span: s.span,
                })
            }
            StmtKind::DbClose { db } => {
                let did = self.resolve_word_ref(db, &[None], "veritabanı", false)?;
                if self.vars[did.0 as usize].ty != Ty::DbConn
                    && self.vars[did.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0359",
                        s.span,
                        format!(
                            "`{}` bir veritabanı bağlantısı değil.",
                            self.vars[did.0 as usize].name
                        ),
                    ));
                }
                Some(TStmt {
                    kind: TStmtKind::DbClose { db: did },
                    span: s.span,
                })
            }
            StmtKind::GuiApp { name, body } => {
                let n = name.as_ref().map(|e| self.expr(e));
                let b = self.block_stmts(body, false);
                Some(TStmt {
                    kind: TStmtKind::GuiApp { name: n, body: b },
                    span: s.span,
                })
            }
            StmtKind::GuiWindowProp {
                title,
                width,
                height,
            } => {
                let t = title.as_ref().map(|e| self.expr(e));
                let w = width.as_ref().map(|e| self.expr(e));
                let h = height.as_ref().map(|e| self.expr(e));
                Some(TStmt {
                    kind: TStmtKind::GuiWindowProp {
                        title: t,
                        width: w,
                        height: h,
                    },
                    span: s.span,
                })
            }
            StmtKind::GuiAddWidget { kind, text, hint } => {
                let tx = self.expr(text);
                let hn = hint.as_ref().map(|e| self.expr(e));
                Some(TStmt {
                    kind: TStmtKind::GuiAddWidget {
                        kind: *kind,
                        text: tx,
                        hint: hn,
                    },
                    span: s.span,
                })
            }
            StmtKind::GuiOnClick { button, body } => {
                let bt = self.expr(button);
                let idx = self.reg.funcs.len();
                self.reg.states.push(InstState::Done(None));
                self.reg.funcs.push(None);
                let mut sub = Checker {
                    sm: self.sm,
                    reg: self.reg,
                    cur_mod: self.cur_mod,
                    vars: Vec::new(),
                    scopes: vec![HashMap::new()],
                    dead: HashMap::new(),
                    loop_depth: 0,
                    in_func_idx: Some(idx),
                    in_http_route: false,
                    cur_ret: None,
                    seen_void_ret: false,
                    enclosing_visible: HashMap::new(),
                    capture_by_key: HashMap::new(),
                    captures_out: Vec::new(),
                    capture_env_tys: Vec::new(),
                    materialized_captures: HashMap::new(),
                    materialized_inits: Vec::new(),
                    type_env: HashMap::new(),
                    diags: Vec::new(),
                };
                let tbody = sub.block_stmts(body, false);
                self.diags.extend(sub.diags);
                self.reg.funcs[idx] = Some(TFunc {
                    symbol_name: format!("__kadir_gui_tikla_{idx}"),
                    param_count: 0,
                    is_closure: false,
                    closure_env: Vec::new(),
                    vars: sub.vars,
                    ret: None,
                    body: tbody,
                });
                Some(TStmt {
                    kind: TStmtKind::GuiOnClick {
                        button: bt,
                        handler_func_idx: idx as u32,
                    },
                    span: s.span,
                })
            }
            StmtKind::GuiLifecycle { kind, body } => {
                let idx = self.reg.funcs.len();
                self.reg.states.push(InstState::Done(None));
                self.reg.funcs.push(None);
                let mut sub = Checker {
                    sm: self.sm,
                    reg: self.reg,
                    cur_mod: self.cur_mod,
                    vars: Vec::new(),
                    scopes: vec![HashMap::new()],
                    dead: HashMap::new(),
                    loop_depth: 0,
                    in_func_idx: Some(idx),
                    in_http_route: false,
                    cur_ret: None,
                    seen_void_ret: false,
                    enclosing_visible: HashMap::new(),
                    capture_by_key: HashMap::new(),
                    captures_out: Vec::new(),
                    capture_env_tys: Vec::new(),
                    materialized_captures: HashMap::new(),
                    materialized_inits: Vec::new(),
                    type_env: HashMap::new(),
                    diags: Vec::new(),
                };
                let tbody = sub.block_stmts(body, false);
                self.diags.extend(sub.diags);
                self.reg.funcs[idx] = Some(TFunc {
                    symbol_name: format!("__kadir_gui_yasam_{idx}"),
                    param_count: 0,
                    is_closure: false,
                    closure_env: Vec::new(),
                    vars: sub.vars,
                    ret: None,
                    body: tbody,
                });
                Some(TStmt {
                    kind: TStmtKind::GuiLifecycle {
                        kind: *kind,
                        handler_func_idx: idx as u32,
                    },
                    span: s.span,
                })
            }
            StmtKind::GuiMessage(msg) => {
                let m = self.expr(msg);
                Some(TStmt {
                    kind: TStmtKind::GuiMessage(m),
                    span: s.span,
                })
            }
            StmtKind::GuiRun => Some(TStmt {
                kind: TStmtKind::GuiRun,
                span: s.span,
            }),
            StmtKind::GameApp(body) => {
                let b = self.block_stmts(body, false);
                Some(TStmt {
                    kind: TStmtKind::GameApp(b),
                    span: s.span,
                })
            }
            StmtKind::GameWindowProp {
                title,
                width,
                height,
            } => Some(TStmt {
                kind: TStmtKind::GameWindowProp {
                    title: title.as_ref().map(|e| self.expr(e)),
                    width: width.as_ref().map(|e| self.expr(e)),
                    height: height.as_ref().map(|e| self.expr(e)),
                },
                span: s.span,
            }),
            StmtKind::GameEntity {
                name,
                x,
                y,
                w,
                h,
                color,
            } => {
                let mut tx = self.expr(x);
                let mut ty = self.expr(y);
                let mut tw = self.expr(w);
                let mut th = self.expr(h);
                for ex in [&mut tx, &mut ty, &mut tw, &mut th] {
                    if ex.ty == Ty::Tam {
                        let sp = ex.span;
                        let inner = std::mem::replace(
                            ex,
                            TExpr {
                                kind: TExprKind::Float(0.0),
                                ty: Ty::Ondalik,
                                span: sp,
                            },
                        );
                        *ex = TExpr {
                            kind: TExprKind::IntToFloat(Box::new(inner)),
                            ty: Ty::Ondalik,
                            span: sp,
                        };
                    }
                }
                let tc = self.expr(color);
                Some(TStmt {
                    kind: TStmtKind::GameEntity {
                        name: name.clone(),
                        x: Box::new(tx),
                        y: Box::new(ty),
                        w: Box::new(tw),
                        h: Box::new(th),
                        color: Box::new(tc),
                    },
                    span: s.span,
                })
            }
            StmtKind::GameLoop(body) => {
                let idx = self.reg.funcs.len();
                self.reg.states.push(InstState::Done(None));
                self.reg.funcs.push(None);
                let mut sub = Checker {
                    sm: self.sm,
                    reg: self.reg,
                    cur_mod: self.cur_mod,
                    vars: Vec::new(),
                    scopes: vec![HashMap::new()],
                    dead: HashMap::new(),
                    loop_depth: 0,
                    in_func_idx: Some(idx),
                    in_http_route: false,
                    cur_ret: None,
                    seen_void_ret: false,
                    enclosing_visible: HashMap::new(),
                    capture_by_key: HashMap::new(),
                    captures_out: Vec::new(),
                    capture_env_tys: Vec::new(),
                    materialized_captures: HashMap::new(),
                    materialized_inits: Vec::new(),
                    type_env: HashMap::new(),
                    diags: Vec::new(),
                };
                let tbody = sub.block_stmts(body, false);
                self.diags.extend(sub.diags);
                self.reg.funcs[idx] = Some(TFunc {
                    symbol_name: format!("__kadir_oyun_kare_{idx}"),
                    param_count: 0,
                    is_closure: false,
                    closure_env: Vec::new(),
                    vars: sub.vars,
                    ret: None,
                    body: tbody,
                });
                Some(TStmt {
                    kind: TStmtKind::GameLoop {
                        handler_func_idx: idx as u32,
                    },
                    span: s.span,
                })
            }
            StmtKind::GameClear(c) => Some(TStmt {
                kind: TStmtKind::GameClear(self.expr(c)),
                span: s.span,
            }),
            StmtKind::GameDrawEntity(name) => Some(TStmt {
                kind: TStmtKind::GameDrawEntity(name.clone()),
                span: s.span,
            }),
            StmtKind::GameDrawText { text, x, y } => Some(TStmt {
                kind: TStmtKind::GameDrawText {
                    text: self.expr(text),
                    x: x.as_ref().map(|e| self.expr(e)),
                    y: y.as_ref().map(|e| self.expr(e)),
                },
                span: s.span,
            }),
            StmtKind::GameMoveEntity { name, dir, amount } => {
                let mut amt = self.expr(amount);
                if amt.ty == Ty::Tam {
                    let sp = amt.span;
                    amt = TExpr {
                        kind: TExprKind::IntToFloat(Box::new(amt)),
                        ty: Ty::Ondalik,
                        span: sp,
                    };
                }
                Some(TStmt {
                    kind: TStmtKind::GameMoveEntity {
                        name: name.clone(),
                        dir: *dir,
                        amount: amt,
                    },
                    span: s.span,
                })
            }
            StmtKind::GamePlaySound(snd) => Some(TStmt {
                kind: TStmtKind::GamePlaySound(self.expr(snd)),
                span: s.span,
            }),
            StmtKind::GameStart => Some(TStmt {
                kind: TStmtKind::GameStart,
                span: s.span,
            }),
            StmtKind::GameStop => Some(TStmt {
                kind: TStmtKind::GameStop,
                span: s.span,
            }),
            StmtKind::RecordDef { name, .. } => {
                self.diags.push(err(
                    "K0354",
                    name.span,
                    "Tür tanımları yalnızca dosyanın üst düzeyinde yapılabilir.",
                ));
                None
            }
            StmtKind::ModuleUse { name, .. } => {
                self.diags.push(err(
                    "K0366",
                    name.span,
                    "`kütüphanesini kullan.` bildirimi yalnızca dosyanın üst düzeyinde yazılabilir.",
                ));
                None
            }
            StmtKind::Export { name, .. } => {
                self.diags.push(err(
                    "K0367",
                    name.span,
                    "`dışarıya aç.` bildirimi yalnızca dosyanın üst düzeyinde yazılabilir.",
                ));
                None
            }
            StmtKind::RecordCreate {
                var,
                module,
                record_type,
                type_args,
                fields,
            } => {
                if let Some(b) = self.lookup(&var.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        var.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Var olan bir değişkeni başka bir kayıtla değiştiremezsin."
                        ),
                    ));
                    return None;
                }
                let rec_expr =
                    self.build_record_new(module.as_ref(), record_type, type_args, fields, s.span)?;
                let vid = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: var.text.clone(),
                    ty: rec_expr.ty.clone(),
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().unwrap().insert(
                    var.key.clone(),
                    Binding {
                        id: vid,
                        def_span: var.span,
                    },
                );
                self.dead.remove(&var.key);
                Some(TStmt {
                    kind: TStmtKind::Define(vid, rec_expr),
                    span: s.span,
                })
            }
            StmtKind::EnumDef { .. } => None,
            StmtKind::EnumCreate {
                var,
                module,
                enum_type,
                variant,
                fields,
            } => {
                if let Some(b) = self.lookup(&var.key) {
                    let line = self.line_of(b.def_span);
                    let shown = self.vars[b.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0303",
                        var.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Başka bir ad kullan."
                        ),
                    ));
                    return None;
                }
                let enum_expr = self.check_enum_create_block(
                    module.as_ref(),
                    enum_type,
                    variant,
                    fields,
                    s.span,
                )?;
                let vid = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: var.text.clone(),
                    ty: enum_expr.ty.clone(),
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    var.key.clone(),
                    Binding {
                        id: vid,
                        def_span: var.span,
                    },
                );
                self.dead.remove(&var.key);
                Some(TStmt {
                    kind: TStmtKind::Define(vid, enum_expr),
                    span: s.span,
                })
            }
            StmtKind::FieldUpdate {
                target,
                chain,
                value,
            } => {
                let var_id = self.resolve_word_ref(
                    target,
                    &[Some(Case::Genitive)],
                    "alan güncelleme",
                    true,
                )?;
                if !self.ensure_mutable(var_id, s.span, "alan güncelleme") {
                    return None;
                }
                let start_ty = self.vars[var_id.0 as usize].ty.clone();
                let path = self.resolve_field_chain(&start_ty, chain, s.span)?;
                let expected_ty = path.last().unwrap().2.clone();
                let mut val = self.expr(value);
                if val.ty == Ty::Hata {
                    return None;
                }
                if expected_ty == Ty::Ondalik && val.ty == Ty::Tam {
                    val = Self::widen(val);
                }
                if val.ty != expected_ty {
                    self.diags.push(terr(
                        "K0355",
                        value.span,
                        format!(
                            "Bu alan `{}` türünde ama `{}` türünde değer verdin.",
                            self.ty_ad(&expected_ty),
                            self.ty_ad(&val.ty)
                        ),
                    ));
                    return None;
                }
                Some(TStmt {
                    kind: TStmtKind::RecordFieldUpdate {
                        target_var: var_id,
                        path,
                        value: val,
                    },
                    span: s.span,
                })
            }
        }
    }

    fn resolve_enum_ref(&mut self, module: Option<&Ident>, name: &Ident) -> Option<u32> {
        let ms = &self.reg.mod_scopes[self.cur_mod];
        if let Some(m_id) = module {
            let Some(&target_idx) = ms.imported.get(&m_id.key) else {
                self.diags.push(err(
                    "K0361",
                    m_id.span,
                    format!("`{}` kütüphanesi bu dosyada kullanılmamış.", m_id.text),
                ));
                return None;
            };
            let target_ms = &self.reg.mod_scopes[target_idx];
            if let Some(&eid) = target_ms.exported_enums.get(&name.key) {
                Some(eid)
            } else if target_ms.local_enums.contains_key(&name.key) {
                self.diags.push(err(
                    "K0364",
                    name.span,
                    format!(
                        "`{}` kütüphanesindeki `{}` durumu dışarıya açılmamış.",
                        m_id.text, name.text
                    ),
                ));
                None
            } else {
                self.diags.push(err(
                    "K0372",
                    name.span,
                    format!(
                        "`{}` kütüphanesinde `{}` adında bir durum yok.",
                        m_id.text, name.text
                    ),
                ));
                None
            }
        } else if let Some(&eid) = ms.local_enums.get(&name.key) {
            Some(eid)
        } else {
            self.diags.push(err(
                "K0372",
                name.span,
                format!("`{}` adında tanımlı bir durum türü yok.", name.text),
            ));
            None
        }
    }

    fn check_match_stmt(
        &mut self,
        scrutinee: &Expr,
        arms: &[MatchArm],
        span: Span,
    ) -> Option<TStmt> {
        let scrut = self.expr(scrutinee);
        if scrut.ty == Ty::Hata {
            return None;
        }
        if !matches!(scrut.ty, Ty::Enum(_)) {
            self.diags.push(terr(
                "K0380",
                scrutinee.span,
                format!(
                    "`eşle` yalnızca bir durum (`durum`) değeri üzerinde kullanılabilir; burada `{}` var.",
                    scrut.ty.ad()
                ),
            ));
            return None;
        }

        let mut t_arms = Vec::with_capacity(arms.len());
        let mut seen_rows: Vec<Vec<MatPat>> = Vec::new();
        let mut all_pats_ok = true;

        for arm in arms {
            self.scopes.push(HashMap::new());
            let mut seen_binds = std::collections::HashSet::new();
            let pat_res = self.check_pattern(&arm.pattern, &scrut.ty, &mut seen_binds);
            let body = self.block_stmts(&arm.body, false);
            let scope = self.scopes.pop().expect("kapsam yığını boş olamaz");
            for (k, b) in scope {
                self.dead
                    .insert(k, (self.vars[b.id.0 as usize].name.clone(), b.def_span));
            }

            match pat_res {
                Some((tpat, mpat)) => {
                    if !is_useful(
                        &seen_rows,
                        std::slice::from_ref(&mpat),
                        std::slice::from_ref(&scrut.ty),
                        &self.reg.enums,
                    ) {
                        self.diags.push(err(
                            "K0386",
                            arm.pattern.span,
                            "Bu eşleştirme koluna hiçbir zaman ulaşılamaz; önceki kollar bu durumu zaten kapsıyor.",
                        ));
                    }
                    seen_rows.push(vec![mpat]);
                    t_arms.push(TMatchArm {
                        pattern: tpat,
                        body,
                    });
                }
                None => {
                    all_pats_ok = false;
                }
            }
        }

        if all_pats_ok {
            let missing = collect_missing_witnesses(&seen_rows, &scrut.ty, &self.reg.enums);
            if !missing.is_empty() {
                let joined = missing.join(", ");
                self.diags.push(err(
                    "K0387",
                    span,
                    format!("Bu eşlemede şu durumlar eksik: {joined}."),
                ));
            }
        }

        Some(TStmt {
            kind: TStmtKind::Match {
                scrutinee: scrut,
                arms: t_arms,
            },
            span,
        })
    }

    fn check_pattern(
        &mut self,
        pat: &Pattern,
        expected: &Ty,
        seen_binds: &mut std::collections::HashSet<String>,
    ) -> Option<(TPattern, MatPat)> {
        match &pat.kind {
            PatternKind::Wildcard => Some((
                TPattern {
                    kind: TPatternKind::Wildcard,
                    ty: expected.clone(),
                },
                MatPat::Wild,
            )),
            PatternKind::Bind(id) => {
                if !seen_binds.insert(id.key.clone()) {
                    self.diags.push(err(
                        "K0385",
                        id.span,
                        format!(
                            "`{}` bağlama adı aynı desende birden fazla kez kullanılamaz.",
                            id.text
                        ),
                    ));
                    return None;
                }
                if let Some(prev) = self.lookup(&id.key) {
                    let line = self.sm.line_col(prev.def_span.start).0;
                    let shown = self.vars[prev.id.0 as usize].name.clone();
                    self.diags.push(err(
                        "K0304",
                        id.span,
                        format!(
                            "`{shown}` zaten var ({line}. satırda tanımlamıştın). Başka bir ad kullan."
                        ),
                    ));
                    return None;
                }
                let vid = VarId(self.vars.len() as u32);
                self.vars.push(VarInfo {
                    name: id.text.clone(),
                    ty: expected.clone(),
                    readonly: false,
                    is_const: false,
                });
                self.scopes.last_mut().expect("kapsam").insert(
                    id.key.clone(),
                    Binding {
                        id: vid,
                        def_span: id.span,
                    },
                );
                Some((
                    TPattern {
                        kind: TPatternKind::Bind {
                            var: vid,
                            ty: expected.clone(),
                        },
                        ty: expected.clone(),
                    },
                    MatPat::Wild,
                ))
            }
            PatternKind::EnumVariant {
                module,
                enum_type,
                type_args,
                variant,
                args,
            } => {
                let Ty::Enum(expected_eid) = *expected else {
                    if *expected != Ty::Hata {
                        self.diags.push(terr(
                            "K0381",
                            pat.span,
                            format!(
                                "`{}` türünde durum deseni kullanılamaz; yalnızca değişken adı veya `_` yazabilirsin.",
                                expected.ad()
                            ),
                        ));
                    }
                    return None;
                };
                let resolved_eid = if module.is_none()
                    && let Some(tmpl_idx) =
                        self.reg.find_generic_enum_in(self.cur_mod, &enum_type.key)
                {
                    if type_args.is_empty() {
                        let tmpl_id = &self.reg.generic_enums[tmpl_idx].tmpl_id;
                        if self.reg.mono_reverse.get(&expected_eid) == Some(tmpl_id) {
                            expected_eid
                        } else {
                            let expected_name = self.reg.enums[expected_eid as usize].name.clone();
                            let got_name = self.reg.generic_enums[tmpl_idx].name.clone();
                            self.diags.push(terr(
                                "K0382",
                                pat.span,
                                format!(
                                    "Bu eşlemede `{expected_name}` durumu bekleniyordu ama `{got_name}` desenini yazdın."
                                ),
                            ));
                            return None;
                        }
                    } else {
                        self.resolve_generic_enum_with_args(tmpl_idx, type_args, enum_type.span)?
                    }
                } else {
                    if !type_args.is_empty() {
                        self.diags.push(err(
                            "K0388",
                            enum_type.span,
                            format!("`{}` türü genel tür argümanı almaz.", enum_type.text),
                        ));
                        return None;
                    }
                    self.resolve_enum_ref(module.as_ref(), enum_type)?
                };
                if resolved_eid != expected_eid {
                    let expected_name = self.reg.enums[expected_eid as usize].name.clone();
                    let got_name = self.reg.enums[resolved_eid as usize].name.clone();
                    self.diags.push(terr(
                        "K0382",
                        pat.span,
                        format!(
                            "Bu eşlemede `{expected_name}` durumu bekleniyordu ama `{got_name}` desenini yazdın."
                        ),
                    ));
                    return None;
                }
                let schema = self.reg.enums[expected_eid as usize].clone();
                let Some(var_schema) = schema.variants.iter().find(|v| v.key == variant.key) else {
                    self.diags.push(err(
                        "K0373",
                        variant.span,
                        format!(
                            "`{}` durumunda `{}` adında bir seçenek yok.",
                            schema.name, variant.text
                        ),
                    ));
                    return None;
                };
                let n_fields = var_schema.fields.len();
                let any_named = args.iter().any(|a| a.field_name.is_some());
                let all_named = args.iter().all(|a| a.field_name.is_some());
                if !args.is_empty() && any_named && !all_named {
                    self.diags.push(err(
                        "K0384",
                        pat.span,
                        "Durum deseninde adlandırılmış ve konumsal alanlar karıştırılamaz.",
                    ));
                    return None;
                }

                let mut ordered_pats: Vec<Option<&Pattern>> = vec![None; n_fields];
                if all_named && !args.is_empty() {
                    let mut ok = true;
                    for a in args {
                        let fname = a.field_name.as_ref().unwrap();
                        let Some(idx) = var_schema.fields.iter().position(|f| f.key == fname.key)
                        else {
                            self.diags.push(err(
                                "K0357",
                                fname.span,
                                format!(
                                    "`{}::{}` seçeneğinde `{}` adında bir alan yok.",
                                    schema.name, var_schema.name, fname.text
                                ),
                            ));
                            ok = false;
                            continue;
                        };
                        if ordered_pats[idx].is_some() {
                            self.diags.push(err(
                                "K0358",
                                fname.span,
                                format!(
                                    "`{}` alanı desende birden fazla kez verildi.",
                                    var_schema.fields[idx].name
                                ),
                            ));
                            ok = false;
                            continue;
                        }
                        ordered_pats[idx] = Some(&a.pattern);
                    }
                    if !ok {
                        return None;
                    }
                    for (idx, slot) in ordered_pats.iter().enumerate() {
                        if slot.is_none() {
                            self.diags.push(err(
                                "K0359",
                                pat.span,
                                format!(
                                    "`{}::{}` deseninde `{}` alanı eksik bırakıldı.",
                                    schema.name, var_schema.name, var_schema.fields[idx].name
                                ),
                            ));
                            ok = false;
                        }
                    }
                    if !ok {
                        return None;
                    }
                } else {
                    if args.len() != n_fields {
                        self.diags.push(err(
                            "K0383",
                            pat.span,
                            format!(
                                "`{}::{}` seçeneği {} alan bekliyor ama {} desen verdin.",
                                schema.name,
                                var_schema.name,
                                n_fields,
                                args.len()
                            ),
                        ));
                        return None;
                    }
                    for (idx, a) in args.iter().enumerate() {
                        ordered_pats[idx] = Some(&a.pattern);
                    }
                }

                let mut t_fields = Vec::with_capacity(n_fields);
                let mut m_sub = Vec::with_capacity(n_fields);
                let mut ok = true;
                for (idx, sub_opt) in ordered_pats.into_iter().enumerate() {
                    let sub_pat = sub_opt.unwrap();
                    let fty = var_schema.fields[idx].ty.clone();
                    match self.check_pattern(sub_pat, &fty, seen_binds) {
                        Some((tp, mp)) => {
                            t_fields.push((idx as u32, fty, tp));
                            m_sub.push(mp);
                        }
                        None => ok = false,
                    }
                }
                if !ok {
                    return None;
                }

                Some((
                    TPattern {
                        kind: TPatternKind::EnumVariant {
                            enum_id: expected_eid,
                            tag: var_schema.tag,
                            fields: t_fields,
                        },
                        ty: expected.clone(),
                    },
                    MatPat::Ctor {
                        enum_id: expected_eid,
                        tag: var_schema.tag,
                        arity: n_fields,
                        sub: m_sub,
                    },
                ))
            }
        }
    }

    fn check_enum_create_block(
        &mut self,
        module: Option<&Ident>,
        enum_type: &Ident,
        variant: &Ident,
        fields: &[RecordFieldInit],
        span: Span,
    ) -> Option<TExpr> {
        let eid = self.resolve_enum_ref(module, enum_type)?;
        let schema = self.reg.enums[eid as usize].clone();
        let Some(var_schema) = schema
            .variants
            .iter()
            .find(|v| v.key == variant.key)
            .cloned()
        else {
            self.diags.push(err(
                "K0373",
                variant.span,
                format!(
                    "`{}` durumunda `{}` adında bir seçenek yok.",
                    schema.name, variant.text
                ),
            ));
            return None;
        };
        let mut by_idx: Vec<Option<TExpr>> = vec![None; var_schema.fields.len()];
        let mut ok = true;
        for f in fields {
            let keys: Vec<String> = var_schema.fields.iter().map(|rf| rf.key.clone()).collect();
            let (fspan, surface) = match &f.field_ref {
                WordRef::Word(id) => (id.span, id.text.clone()),
                WordRef::Apostrophe { word, span, .. } => (*span, word.text.clone()),
            };
            let idx = match morph::resolve_field_word(&surface, &keys) {
                ResolveResult::Unique(c) => {
                    var_schema.fields.iter().position(|rf| rf.key == c.stem_key)
                }
                ResolveResult::Ambiguous(_) | ResolveResult::NotFound { .. } => None,
            };
            let Some(i) = idx else {
                self.diags.push(err(
                    "K0357",
                    fspan,
                    format!(
                        "`{}::{}` seçeneğinde `{surface}` adında bir alan yok.",
                        schema.name, var_schema.name
                    ),
                ));
                ok = false;
                continue;
            };
            if by_idx[i].is_some() {
                self.diags.push(err(
                    "K0358",
                    fspan,
                    format!(
                        "`{}` alanı birden fazla kez verildi.",
                        var_schema.fields[i].name
                    ),
                ));
                ok = false;
                continue;
            }
            let expected_ty = var_schema.fields[i].ty.clone();
            let mut val = match &f.value {
                RecordFieldInitValue::Expr(e) => self.expr(e),
                RecordFieldInitValue::Nested {
                    module,
                    record_type,
                    fields,
                } => match self.build_record_new(module.as_ref(), record_type, &[], fields, f.span)
                {
                    Some(ne) => ne,
                    None => {
                        ok = false;
                        continue;
                    }
                },
            };
            if val.ty == Ty::Hata {
                ok = false;
                continue;
            }
            if expected_ty == Ty::Ondalik && val.ty == Ty::Tam {
                val = Self::widen(val);
            }
            if val.ty != expected_ty {
                self.diags.push(terr(
                    "K0355",
                    val.span,
                    format!(
                        "`{}` alanı `{}` türünde olmalı ama `{}` var.",
                        var_schema.fields[i].name,
                        self.ty_ad(&expected_ty),
                        self.ty_ad(&val.ty)
                    ),
                ));
                ok = false;
                continue;
            }
            by_idx[i] = Some(val);
        }
        let mut values = Vec::with_capacity(var_schema.fields.len());
        let mut field_types = Vec::with_capacity(var_schema.fields.len());
        for (i, slot) in by_idx.into_iter().enumerate() {
            if let Some(v) = slot {
                field_types.push(var_schema.fields[i].ty.clone());
                values.push(v);
            } else {
                self.diags.push(err(
                    "K0359",
                    span,
                    format!(
                        "`{}::{}` oluşturulurken `{}` alanı eksik bırakıldı.",
                        schema.name, var_schema.name, var_schema.fields[i].name
                    ),
                ));
                ok = false;
            }
        }
        if !ok {
            return None;
        }
        Some(TExpr {
            kind: TExprKind::EnumNew {
                enum_id: eid,
                tag: var_schema.tag,
                field_types,
                values,
            },
            ty: Ty::Enum(eid),
            span,
        })
    }

    fn resolve_generic_enum_with_args(
        &mut self,
        tmpl_idx: usize,
        type_args: &[TypeExpr],
        span: Span,
    ) -> Option<u32> {
        let expected_n = self.reg.generic_enums[tmpl_idx].param_count;
        if type_args.len() != expected_n {
            let tname = self.reg.generic_enums[tmpl_idx].name.clone();
            self.diags.push(err(
                "K0388",
                span,
                format!(
                    "`{tname}` türü {expected_n} tür parametresi bekliyor ama {} tane verdin.",
                    type_args.len()
                ),
            ));
            return None;
        }
        let mut resolved = Vec::with_capacity(type_args.len());
        for a in type_args {
            let t = resolve_type_expr_in_env(
                a,
                self.cur_mod,
                &self.type_env,
                self.reg,
                span,
                &mut self.diags,
            );
            if t == Ty::Hata {
                return None;
            }
            resolved.push(t);
        }
        self.reg
            .instantiate_generic_enum(tmpl_idx, resolved, span, &mut self.diags)
    }

    fn check_enum_expr(
        &mut self,
        module: Option<&Ident>,
        enum_type: &Ident,
        type_args: &[TypeExpr],
        variant: &Ident,
        args: &[kadir_syntax::ast::EnumArgInit],
        span: Span,
    ) -> Option<TExpr> {
        let eid = if module.is_none()
            && let Some(tmpl_idx) = self.reg.find_generic_enum_in(self.cur_mod, &enum_type.key)
        {
            if !type_args.is_empty() {
                self.resolve_generic_enum_with_args(tmpl_idx, type_args, enum_type.span)?
            } else {
                // Argümanlardan tür parametresi çıkarımı (örn. Seçenek::Var(42) veya Düğüm(10, ...))
                let tmpl = self.reg.generic_enums[tmpl_idx].clone();
                let Some(v_tmpl) = tmpl.variants.iter().find(|v| v.key == variant.key) else {
                    self.diags.push(err(
                        "K0373",
                        variant.span,
                        format!(
                            "`{}` durumunda `{}` adında bir seçenek yok.",
                            tmpl.name, variant.text
                        ),
                    ));
                    return None;
                };
                if v_tmpl.fields.len() == args.len() && !args.is_empty() {
                    let mut inferred: Vec<Option<Ty>> = vec![None; tmpl.param_count];
                    let mut eval_vals = Vec::with_capacity(args.len());
                    let mut matched = true;
                    for (idx, a) in args.iter().enumerate() {
                        let f_idx = if let Some(fn_id) = &a.name {
                            match v_tmpl.fields.iter().position(|f| f.1 == fn_id.key) {
                                Some(p) => p,
                                None => {
                                    matched = false;
                                    break;
                                }
                            }
                        } else {
                            idx
                        };
                        let val_te = self.expr(&a.value);
                        if val_te.ty == Ty::Hata {
                            return None;
                        }
                        if !unify_generic_type(
                            &v_tmpl.fields[f_idx].2,
                            &val_te.ty,
                            self.reg,
                            &mut inferred,
                        ) {
                            matched = false;
                            break;
                        }
                        eval_vals.push((f_idx, val_te));
                    }
                    if matched && inferred.iter().all(Option::is_some) {
                        let resolved_args: Vec<Ty> =
                            inferred.into_iter().map(|o| o.unwrap()).collect();
                        let eid = self.reg.instantiate_generic_enum(
                            tmpl_idx,
                            resolved_args,
                            enum_type.span,
                            &mut self.diags,
                        )?;
                        let schema = self.reg.enums[eid as usize].clone();
                        let var_schema = &schema.variants[v_tmpl.tag as usize];
                        let mut ordered: Vec<Option<TExpr>> = vec![None; var_schema.fields.len()];
                        for (f_idx, te) in eval_vals {
                            ordered[f_idx] = Some(te);
                        }
                        let values: Vec<TExpr> = ordered.into_iter().flatten().collect();
                        let field_types: Vec<Ty> =
                            var_schema.fields.iter().map(|f| f.ty.clone()).collect();
                        return Some(TExpr {
                            kind: TExprKind::EnumNew {
                                enum_id: eid,
                                tag: v_tmpl.tag,
                                field_types,
                                values,
                            },
                            ty: Ty::Enum(eid),
                            span,
                        });
                    }
                }
                let ex = if tmpl.name == "Seçenek" {
                    "Seçenek[tam sayı]::Yok"
                } else if tmpl.name == "Sonuç" {
                    "Sonuç[tam sayı, metin]::Başarılı(42)"
                } else {
                    "Tür[tam sayı]::Seçenek"
                };
                self.diags.push(err(
                    "K0389",
                    span,
                    format!(
                        "`{}::{}` için tür argümanları çıkarılamadı; açıkça tür belirt (ör. `{ex}`).",
                        tmpl.name, variant.text
                    ),
                ));
                return None;
            }
        } else {
            if !type_args.is_empty() {
                self.diags.push(err(
                    "K0388",
                    enum_type.span,
                    format!("`{}` türü genel tür argümanı almaz.", enum_type.text),
                ));
                return None;
            }
            self.resolve_enum_ref(module, enum_type)?
        };
        let schema = self.reg.enums[eid as usize].clone();
        let Some(var_schema) = schema
            .variants
            .iter()
            .find(|v| v.key == variant.key)
            .cloned()
        else {
            self.diags.push(err(
                "K0373",
                variant.span,
                format!(
                    "`{}` durumunda `{}` adında bir seçenek yok.",
                    schema.name, variant.text
                ),
            ));
            return None;
        };
        let has_named = args.iter().any(|a| a.name.is_some());
        let has_pos = args.iter().any(|a| a.name.is_none());
        if has_named && has_pos {
            self.diags.push(err(
                "K0357",
                span,
                "Durum argümanlarında adlandırılmış ve sırasal biçimi karıştıramazsın.",
            ));
            return None;
        }
        let mut by_idx: Vec<Option<TExpr>> = vec![None; var_schema.fields.len()];
        let mut ok = true;
        if has_named {
            for a in args {
                let n = a.name.as_ref().unwrap();
                let Some(i) = var_schema.fields.iter().position(|rf| rf.key == n.key) else {
                    self.diags.push(err(
                        "K0357",
                        n.span,
                        format!(
                            "`{}::{}` seçeneğinde `{}` adında bir alan yok.",
                            schema.name, var_schema.name, n.text
                        ),
                    ));
                    ok = false;
                    continue;
                };
                if by_idx[i].is_some() {
                    self.diags.push(err(
                        "K0358",
                        n.span,
                        format!(
                            "`{}` alanı birden fazla kez verildi.",
                            var_schema.fields[i].name
                        ),
                    ));
                    ok = false;
                    continue;
                }
                let expected_ty = var_schema.fields[i].ty.clone();
                let mut val = self.expr(&a.value);
                if val.ty == Ty::Hata {
                    ok = false;
                    continue;
                }
                if expected_ty == Ty::Ondalik && val.ty == Ty::Tam {
                    val = Self::widen(val);
                }
                if val.ty != expected_ty {
                    self.diags.push(terr(
                        "K0355",
                        val.span,
                        format!(
                            "`{}` alanı `{}` türünde olmalı ama `{}` var.",
                            var_schema.fields[i].name,
                            self.ty_ad(&expected_ty),
                            self.ty_ad(&val.ty)
                        ),
                    ));
                    ok = false;
                    continue;
                }
                by_idx[i] = Some(val);
            }
        } else {
            if args.len() > var_schema.fields.len() {
                self.diags.push(err(
                    "K0357",
                    span,
                    format!(
                        "`{}::{}` seçeneği {} alan bekliyor ama {} argüman verdin.",
                        schema.name,
                        var_schema.name,
                        var_schema.fields.len(),
                        args.len()
                    ),
                ));
                return None;
            }
            for (i, a) in args.iter().enumerate() {
                let expected_ty = var_schema.fields[i].ty.clone();
                let mut val = self.expr(&a.value);
                if val.ty == Ty::Hata {
                    ok = false;
                    continue;
                }
                if expected_ty == Ty::Ondalik && val.ty == Ty::Tam {
                    val = Self::widen(val);
                }
                if val.ty != expected_ty {
                    self.diags.push(terr(
                        "K0355",
                        val.span,
                        format!(
                            "`{}` alanı `{}` türünde olmalı ama `{}` var.",
                            var_schema.fields[i].name,
                            self.ty_ad(&expected_ty),
                            self.ty_ad(&val.ty)
                        ),
                    ));
                    ok = false;
                    continue;
                }
                by_idx[i] = Some(val);
            }
        }
        let mut values = Vec::with_capacity(var_schema.fields.len());
        let mut field_types = Vec::with_capacity(var_schema.fields.len());
        for (i, slot) in by_idx.into_iter().enumerate() {
            if let Some(v) = slot {
                field_types.push(var_schema.fields[i].ty.clone());
                values.push(v);
            } else {
                self.diags.push(err(
                    "K0359",
                    span,
                    format!(
                        "`{}::{}` oluşturulurken `{}` alanı eksik bırakıldı.",
                        schema.name, var_schema.name, var_schema.fields[i].name
                    ),
                ));
                ok = false;
            }
        }
        if !ok {
            return None;
        }
        Some(TExpr {
            kind: TExprKind::EnumNew {
                enum_id: eid,
                tag: var_schema.tag,
                field_types,
                values,
            },
            ty: Ty::Enum(eid),
            span,
        })
    }

    fn ty_ad(&self, ty: &Ty) -> String {
        match ty {
            Ty::Kayit(id) => self
                .reg
                .records
                .get(*id as usize)
                .map(|r| r.name.clone())
                .unwrap_or_else(|| ty.ad()),
            Ty::Enum(id) => self
                .reg
                .enums
                .get(*id as usize)
                .map(|e| e.name.clone())
                .unwrap_or_else(|| ty.ad()),
            _ => ty.ad(),
        }
    }

    fn resolve_record_field(&mut self, rec_id: u32, field_ref: &WordRef) -> Option<(u32, Ty)> {
        let schema = self.reg.records.get(rec_id as usize)?.clone();
        let keys: Vec<String> = schema.fields.iter().map(|f| f.key.clone()).collect();
        let span = match field_ref {
            WordRef::Word(id) => id.span,
            WordRef::Apostrophe { span, .. } => *span,
        };
        let surface = match field_ref {
            WordRef::Word(id) => id.text.clone(),
            WordRef::Apostrophe { word, .. } => word.text.clone(),
        };
        match morph::resolve_field_word(&surface, &keys) {
            ResolveResult::Unique(c) => {
                let idx = schema.fields.iter().position(|f| f.key == c.stem_key)?;
                Some((idx as u32, schema.fields[idx].ty.clone()))
            }
            ResolveResult::Ambiguous(cands) => {
                let names: Vec<String> = cands
                    .iter()
                    .filter_map(|c| {
                        schema
                            .fields
                            .iter()
                            .find(|f| f.key == c.stem_key)
                            .map(|f| f.name.clone())
                    })
                    .collect();
                self.diags.push(err(
                    "K0356",
                    span,
                    format!(
                        "`{surface}` kelimesi `{}` türünde birden fazla alana uyuyor ({}); hangisini kastettiğini netleştir.",
                        schema.name,
                        names.join(", ")
                    ),
                ));
                None
            }
            ResolveResult::NotFound { .. } => {
                self.diags.push(err(
                    "K0357",
                    span,
                    format!("`{}` türünde `{surface}` diye bir alan yok.", schema.name),
                ));
                None
            }
        }
    }

    fn resolve_field_chain(
        &mut self,
        start_ty: &Ty,
        chain: &[WordRef],
        span: Span,
    ) -> Option<Vec<(u32, u32, Ty)>> {
        let mut cur_ty = start_ty.clone();
        let mut out = Vec::with_capacity(chain.len());
        for wref in chain {
            let Ty::Kayit(rec_id) = cur_ty else {
                self.diags.push(terr(
                    "K0358",
                    span,
                    format!(
                        "`{}` bir kayıt türü değil; alanına erişemezsin.",
                        self.ty_ad(&cur_ty)
                    ),
                ));
                return None;
            };
            let (fidx, fty) = self.resolve_record_field(rec_id, wref)?;
            out.push((rec_id, fidx, fty.clone()));
            cur_ty = fty;
        }
        Some(out)
    }

    fn build_record_new(
        &mut self,
        module: Option<&Ident>,
        record_type: &Ident,
        type_args: &[TypeExpr],
        fields: &[RecordFieldInit],
        span: Span,
    ) -> Option<TExpr> {
        let mut pre_evaluated: HashMap<usize, TExpr> = HashMap::new();
        let rec_id = if module.is_none()
            && let Some(tmpl_idx) = self
                .reg
                .find_generic_record_in(self.cur_mod, &record_type.key)
        {
            if !type_args.is_empty() {
                let expected_n = self.reg.generic_records[tmpl_idx].param_count;
                if type_args.len() != expected_n {
                    let tname = self.reg.generic_records[tmpl_idx].name.clone();
                    self.diags.push(err(
                        "K0388",
                        record_type.span,
                        format!(
                            "`{tname}` türü {expected_n} tür parametresi bekliyor ama {} tane verdin.",
                            type_args.len()
                        ),
                    ));
                    return None;
                }
                let mut resolved = Vec::with_capacity(type_args.len());
                for a in type_args {
                    let t = resolve_type_expr_in_env(
                        a,
                        self.cur_mod,
                        &self.type_env,
                        self.reg,
                        record_type.span,
                        &mut self.diags,
                    );
                    if t == Ty::Hata {
                        return None;
                    }
                    resolved.push(t);
                }
                self.reg.instantiate_generic_record(
                    tmpl_idx,
                    resolved,
                    record_type.span,
                    &mut self.diags,
                )?
            } else {
                // Alanlardan tür çıkarımı
                let tmpl = self.reg.generic_records[tmpl_idx].clone();
                let mut inferred: Vec<Option<Ty>> = vec![None; tmpl.param_count];
                for fi in fields {
                    let f_key = match &fi.field_ref {
                        WordRef::Word(id) => id.key.clone(),
                        WordRef::Apostrophe { word, .. } => word.key.clone(),
                    };
                    let Some(fidx) = tmpl.fields.iter().position(|f| f.1 == f_key) else {
                        continue;
                    };
                    let val = match &fi.value {
                        RecordFieldInitValue::Expr(e) => self.expr(e),
                        RecordFieldInitValue::Nested {
                            module: nm,
                            record_type: nt,
                            fields: nf,
                        } => {
                            let Some(ne) = self.build_record_new(nm.as_ref(), nt, &[], nf, fi.span)
                            else {
                                continue;
                            };
                            ne
                        }
                    };
                    if val.ty != Ty::Hata {
                        let _ = unify_generic_type(
                            &tmpl.fields[fidx].2,
                            &val.ty,
                            self.reg,
                            &mut inferred,
                        );
                        pre_evaluated.insert(fidx, val);
                    }
                }
                if !inferred.iter().all(Option::is_some) {
                    self.diags.push(err(
                        "K0389",
                        span,
                        format!(
                            "`{}` kaydının tür parametreleri alanlardan çıkarılamadı; açıkça tür belirt (ör. `{}[tam sayı]`).",
                            tmpl.name, tmpl.name
                        ),
                    ));
                    return None;
                }
                let resolved: Vec<Ty> = inferred.into_iter().map(|o| o.unwrap()).collect();
                self.reg.instantiate_generic_record(
                    tmpl_idx,
                    resolved,
                    record_type.span,
                    &mut self.diags,
                )?
            }
        } else {
            if !type_args.is_empty() {
                self.diags.push(err(
                    "K0388",
                    record_type.span,
                    format!("`{}` türü genel tür argümanı almaz.", record_type.text),
                ));
                return None;
            }
            resolve_record_ref(
                module,
                record_type,
                self.cur_mod,
                &self.reg.mod_scopes,
                &mut self.diags,
            )?
        };
        let schema = self.reg.records[rec_id as usize].clone();
        let mut assigned: Vec<Option<TExpr>> = vec![None; schema.fields.len()];
        let mut ok = true;
        for fi in fields {
            let Some((fidx, fty)) = self.resolve_record_field(rec_id, &fi.field_ref) else {
                ok = false;
                continue;
            };
            let idx = fidx as usize;
            if assigned[idx].is_some() {
                self.diags.push(err(
                    "K0359",
                    fi.span,
                    format!(
                        "`{}` türünde `{}` alanı birden fazla kez verilmiş.",
                        schema.name, schema.fields[idx].name
                    ),
                ));
                ok = false;
                continue;
            }
            let mut val = if let Some(cached) = pre_evaluated.remove(&idx) {
                cached
            } else {
                match &fi.value {
                    RecordFieldInitValue::Expr(e) => self.expr(e),
                    RecordFieldInitValue::Nested {
                        module: nm,
                        record_type: nt,
                        fields: nf,
                    } => {
                        let Some(ne) = self.build_record_new(nm.as_ref(), nt, &[], nf, fi.span)
                        else {
                            ok = false;
                            continue;
                        };
                        ne
                    }
                }
            };
            if val.ty == Ty::Hata {
                ok = false;
                continue;
            }
            if fty == Ty::Ondalik && val.ty == Ty::Tam {
                val = Self::widen(val);
            }
            if val.ty != fty {
                self.diags.push(terr(
                    "K0355",
                    fi.span,
                    format!(
                        "`{}` alanı `{}` türünde ama `{}` türünde değer verdin.",
                        schema.fields[idx].name,
                        self.ty_ad(&fty),
                        self.ty_ad(&val.ty)
                    ),
                ));
                ok = false;
                continue;
            }
            assigned[idx] = Some(val);
        }
        let mut values = Vec::with_capacity(schema.fields.len());
        let mut field_types = Vec::with_capacity(schema.fields.len());
        for (i, slot) in assigned.into_iter().enumerate() {
            field_types.push(schema.fields[i].ty.clone());
            if let Some(v) = slot {
                values.push(v);
            } else {
                self.diags.push(err(
                    "K0359",
                    span,
                    format!(
                        "`{}` kaydı oluşturulurken `{}` alanı eksik bırakıldı.",
                        schema.name, schema.fields[i].name
                    ),
                ));
                ok = false;
            }
        }
        if !ok {
            return None;
        }
        Some(TExpr {
            kind: TExprKind::RecordNew {
                record_id: rec_id,
                field_types,
                values,
            },
            ty: Ty::Kayit(rec_id),
            span,
        })
    }

    fn instantiate_func(
        &mut self,
        def: &FuncDefInfo,
        type_args: &[Ty],
        arg_tys: &[Ty],
        call_span: Span,
    ) -> Option<(usize, Option<Ty>)> {
        let mut instance_key = if def.type_params.is_empty() {
            arg_tys.to_vec()
        } else {
            let mut k = type_args.to_vec();
            k.extend_from_slice(arg_tys);
            k
        };
        let key = (def.global_key.clone(), std::mem::take(&mut instance_key));
        if let Some(&idx) = self.reg.instances.get(&key) {
            return match self.reg.states[idx].clone() {
                InstState::Done(r) => Some((idx, r)),
                InstState::Checking(Some(r)) => Some((idx, Some(r))),
                InstState::Checking(None) => {
                    self.diags.push(terr(
                        "K0347",
                        call_span,
                        format!(
                            "`{}` işi özyinelemeli çağrılmadan önce en az bir yoldan `sonucunu geri ver.` ile dönüş türünü belli etmelidir.",
                            def.name.text
                        ),
                    ));
                    None
                }
            };
        }

        let depths: Vec<usize> = type_args
            .iter()
            .chain(arg_tys.iter())
            .map(|t| self.reg.ty_depth(t))
            .collect();
        if depths.iter().copied().max().unwrap_or(0) >= MAX_TYPE_DEPTH {
            self.diags.push(terr(
                "K0348",
                call_span,
                format!(
                    "`{}` işi için tür iç içelik derinliği sınırı ({MAX_TYPE_DEPTH}) aşıldı; sonsuz tür büyümesi engellendi.",
                    def.name.text
                ),
            ));
            return None;
        }
        for (active_gk, prev_depths) in &self.reg.active_func_insts {
            if active_gk == &def.global_key
                && depths.iter().zip(prev_depths.iter()).any(|(d, pd)| d > pd)
            {
                self.diags.push(terr(
                    "K0348",
                    call_span,
                    format!(
                        "`{}` işi sürekli büyüyen tür argümanıyla özyinelemeli çağrılamaz; sonsuz tür üretimi engellendi.",
                        def.name.text
                    ),
                ));
                return None;
            }
        }

        let active_count = self
            .reg
            .instances
            .keys()
            .filter(|(fk, _)| fk == &def.global_key)
            .count();
        if active_count >= 64 {
            self.diags.push(terr(
                "K0348",
                call_span,
                format!(
                    "`{}` işi çok fazla farklı tür bileşimiyle çağrıldı (en fazla 64); sonsuz tür üretimi (polimorfik özyineleme) engellendi.",
                    def.name.text
                ),
            ));
            return None;
        }

        let idx = self.reg.states.len();
        self.reg.instances.insert(key, idx);
        self.reg.states.push(InstState::Checking(None));
        self.reg.funcs.push(None);
        self.reg
            .active_func_insts
            .push((def.global_key.clone(), depths));

        let mut f_vars = Vec::with_capacity(def.params.len());
        let mut f_scope = HashMap::new();
        for (i, (p, ty)) in def.params.iter().zip(arg_tys.iter()).enumerate() {
            let vid = VarId(i as u32);
            f_vars.push(VarInfo {
                name: p.name.text.clone(),
                ty: ty.clone(),
                readonly: false,
                is_const: false,
            });
            f_scope.insert(
                p.name.key.clone(),
                Binding {
                    id: vid,
                    def_span: p.name.span,
                },
            );
        }
        let fn_type_env: HashMap<String, Ty> = def
            .type_params
            .iter()
            .zip(type_args.iter())
            .map(|(tp, ty)| (tp.key.clone(), ty.clone()))
            .collect();

        let mut fc = Checker {
            sm: self.sm,
            reg: self.reg,
            cur_mod: def.owner_mod,
            vars: f_vars,
            scopes: vec![f_scope],
            dead: HashMap::new(),
            loop_depth: 0,
            in_func_idx: Some(idx),
            in_http_route: false,
            cur_ret: None,
            seen_void_ret: false,
            enclosing_visible: HashMap::new(),
            capture_by_key: HashMap::new(),
            captures_out: Vec::new(),
            capture_env_tys: Vec::new(),
            materialized_captures: HashMap::new(),
            materialized_inits: Vec::new(),
            type_env: fn_type_env,
            diags: Vec::new(),
        };
        let body = fc.block_stmts(&def.body, false);
        let ret_ty = fc.cur_ret.clone();
        let f_vars_done = fc.vars;
        let f_diags = fc.diags;
        self.reg.active_func_insts.pop();

        self.diags.extend(f_diags);
        self.reg.states[idx] = InstState::Done(ret_ty.clone());
        self.reg.funcs[idx] = Some(TFunc {
            symbol_name: format!("kadir_is_{idx}_{}", def.name.key),
            param_count: def.params.len(),
            is_closure: false,
            closure_env: Vec::new(),
            vars: f_vars_done,
            ret: ret_ty.clone(),
            body,
        });
        Some((idx, ret_ty))
    }

    fn poison(span: Span) -> TExpr {
        TExpr {
            kind: TExprKind::Int(0),
            ty: Ty::Hata,
            span,
        }
    }

    fn widen(e: TExpr) -> TExpr {
        if e.ty == Ty::Tam {
            let span = e.span;
            TExpr {
                kind: TExprKind::IntToFloat(Box::new(e)),
                ty: Ty::Ondalik,
                span,
            }
        } else {
            e
        }
    }

    fn expr(&mut self, e: &Expr) -> TExpr {
        let span = e.span;
        match &e.kind {
            ExprKind::Int(v) => TExpr {
                kind: TExprKind::Int(*v),
                ty: Ty::Tam,
                span,
            },
            ExprKind::Float(v) => TExpr {
                kind: TExprKind::Float(*v),
                ty: Ty::Ondalik,
                span,
            },
            ExprKind::Str(s) => TExpr {
                kind: TExprKind::Str(s.clone()),
                ty: Ty::Metin,
                span,
            },
            ExprKind::Template(_) => {
                self.diags.push(terr(
                    "K0323",
                    span,
                    "Metin içine `{değişken}` yerleştirmeyi şu an yalnızca `\"...\" de.` cümlesinde kullanabilirsin.",
                ));
                Self::poison(span)
            }
            ExprKind::Bool(b) => TExpr {
                kind: TExprKind::Bool(*b),
                ty: Ty::Mantik,
                span,
            },
            ExprKind::MonotonicMs => TExpr {
                kind: TExprKind::MonotonicMs,
                ty: Ty::Tam,
                span,
            },
            ExprKind::HttpReqBody => {
                if !self.in_http_route {
                    self.diags.push(err(
                        "K0357",
                        span,
                        "`isteğin gövdesi` yalnızca bir web sunucusu rotası içinde kullanılabilir.",
                    ));
                }
                TExpr {
                    kind: TExprKind::HttpReqBody,
                    ty: Ty::Metin,
                    span,
                }
            }
            ExprKind::HttpReqPath => {
                if !self.in_http_route {
                    self.diags.push(err(
                        "K0357",
                        span,
                        "`isteğin yolu` yalnızca bir web sunucusu rotası içinde kullanılabilir.",
                    ));
                }
                TExpr {
                    kind: TExprKind::HttpReqPath,
                    ty: Ty::Metin,
                    span,
                }
            }
            ExprKind::GuiReadInput(id_expr) => {
                let id_t = self.expr(id_expr);
                TExpr {
                    kind: TExprKind::GuiReadInput(Box::new(id_t)),
                    ty: Ty::Metin,
                    span,
                }
            }
            ExprKind::GameKeyDown(k) => TExpr {
                kind: TExprKind::GameKeyDown(Box::new(self.expr(k))),
                ty: Ty::Mantik,
                span,
            },
            ExprKind::GameCollide(a, b) => TExpr {
                kind: TExprKind::GameCollide(a.clone(), b.clone()),
                ty: Ty::Mantik,
                span,
            },
            ExprKind::GameDeltaTime => TExpr {
                kind: TExprKind::GameDeltaTime,
                ty: Ty::Ondalik,
                span,
            },
            ExprKind::EmptyJsonObj => TExpr {
                kind: TExprKind::EmptyJsonObj,
                ty: Ty::Json,
                span,
            },
            ExprKind::EmptyJsonArr => TExpr {
                kind: TExprKind::EmptyJsonArr,
                ty: Ty::Json,
                span,
            },
            ExprKind::JsonValid(inner) => {
                let x = self.expr(inner);
                if x.ty != Ty::Metin && x.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0355",
                        inner.span,
                        format!(
                            "JSON geçerlilik denetimi metin üzerinde yapılır ama burada {} var.",
                            x.ty.ad()
                        ),
                    ));
                }
                TExpr {
                    kind: TExprKind::JsonValid(Box::new(x)),
                    ty: Ty::Mantik,
                    span,
                }
            }
            ExprKind::EmptyList => TExpr {
                kind: TExprKind::EmptyList,
                ty: Ty::Liste(Box::new(Ty::Bilinmeyen)),
                span,
            },
            ExprKind::EmptyDict => TExpr {
                kind: TExprKind::EmptyDict,
                ty: Ty::Sozluk(Box::new(Ty::Bilinmeyen), Box::new(Ty::Bilinmeyen)),
                span,
            },
            ExprKind::ListLit(items) => {
                if items.is_empty() {
                    return TExpr {
                        kind: TExprKind::EmptyList,
                        ty: Ty::Liste(Box::new(Ty::Bilinmeyen)),
                        span,
                    };
                }
                let mut t_items = Vec::with_capacity(items.len());
                let mut elem_ty: Option<Ty> = None;
                for it in items {
                    let te = self.expr(it);
                    if te.ty == Ty::Hata {
                        return Self::poison(span);
                    }
                    match &elem_ty {
                        None => elem_ty = Some(te.ty.clone()),
                        Some(et) if *et != te.ty => {
                            self.diags.push(terr(
                                "K0328",
                                it.span,
                                format!(
                                    "Listedeki tüm elemanlar aynı türde olmalı; önceki {}, bu ise {}.",
                                    et.ad(),
                                    te.ty.ad()
                                ),
                            ));
                            return Self::poison(span);
                        }
                        _ => {}
                    }
                    t_items.push(te);
                }
                let et = elem_ty.unwrap_or(Ty::Bilinmeyen);
                TExpr {
                    kind: TExprKind::ListLit(t_items),
                    ty: Ty::Liste(Box::new(et)),
                    span,
                }
            }
            ExprKind::Index { target, index } => {
                let t = self.expr(target);
                let idx = self.expr(index);
                if t.ty == Ty::Hata || idx.ty == Ty::Hata {
                    return Self::poison(span);
                }
                match t.ty.clone() {
                    Ty::Liste(ic) => {
                        if idx.ty != Ty::Tam {
                            self.diags.push(terr(
                                "K0329",
                                index.span,
                                format!(
                                    "Liste sırası tam sayı olmalı ama burada {} var.",
                                    idx.ty.ad()
                                ),
                            ));
                            return Self::poison(span);
                        }
                        TExpr {
                            kind: TExprKind::Index {
                                target: Box::new(t),
                                index: Box::new(idx),
                            },
                            ty: *ic,
                            span,
                        }
                    }
                    Ty::Sozluk(k, v) => {
                        if *k == Ty::Bilinmeyen || *v == Ty::Bilinmeyen {
                            self.diags.push(terr(
                                "K0325",
                                target.span,
                                "Bu sözlüğe henüz değer eklenmemiş.",
                            ));
                            return Self::poison(span);
                        }
                        if idx.ty != *k {
                            self.diags.push(terr(
                                "K0328",
                                index.span,
                                format!(
                                    "Sözlük anahtarı {} olmalı ama {} verdin.",
                                    k.ad(),
                                    idx.ty.ad()
                                ),
                            ));
                            return Self::poison(span);
                        }
                        TExpr {
                            kind: TExprKind::DictIndex {
                                target: Box::new(t),
                                key: Box::new(idx),
                            },
                            ty: *v,
                            span,
                        }
                    }
                    Ty::Metin => {
                        if idx.ty != Ty::Tam {
                            self.diags.push(terr(
                                "K0329",
                                index.span,
                                format!(
                                    "Metin karakter sırası tam sayı olmalı ama burada {} var.",
                                    idx.ty.ad()
                                ),
                            ));
                            return Self::poison(span);
                        }
                        TExpr {
                            kind: TExprKind::TextIndex {
                                target: Box::new(t),
                                index: Box::new(idx),
                            },
                            ty: Ty::Metin,
                            span,
                        }
                    }
                    Ty::Json => {
                        if idx.ty == Ty::Metin {
                            TExpr {
                                kind: TExprKind::JsonField {
                                    target: Box::new(t),
                                    key: Box::new(idx),
                                },
                                ty: Ty::Json,
                                span,
                            }
                        } else if idx.ty == Ty::Tam {
                            TExpr {
                                kind: TExprKind::JsonArrayAt {
                                    target: Box::new(t),
                                    index: Box::new(idx),
                                },
                                ty: Ty::Json,
                                span,
                            }
                        } else {
                            self.diags.push(terr(
                                "K0355",
                                index.span,
                                format!("JSON erişimi metin anahtar veya tam sayı sıra ister ama burada {} var.", idx.ty.ad()),
                            ));
                            Self::poison(span)
                        }
                    }
                    diger => {
                        self.diags.push(terr(
                            "K0326",
                            target.span,
                            format!("`[]` ile erişim yalnızca liste, sözlük veya metinde yapılır; burada {} var.", diger.ad()),
                        ));
                        Self::poison(span)
                    }
                }
            }
            ExprKind::ListLen(wref) => {
                let Some(id) =
                    self.resolve_word_ref(wref, &[Some(Case::Genitive)], "eleman sayısı", false)
                else {
                    return Self::poison(span);
                };
                match &self.vars[id.0 as usize].ty {
                    Ty::Liste(_) => TExpr {
                        kind: TExprKind::ListLen(id),
                        ty: Ty::Tam,
                        span,
                    },
                    Ty::Sozluk(_, _) => TExpr {
                        kind: TExprKind::DictLen(id),
                        ty: Ty::Tam,
                        span,
                    },
                    Ty::Json => TExpr {
                        kind: TExprKind::JsonLen(id),
                        ty: Ty::Tam,
                        span,
                    },
                    Ty::Hata => Self::poison(span),
                    diger => {
                        self.diags.push(terr(
                            "K0326",
                            span,
                            format!(
                                "`{}` bir liste veya sözlük değil ({}); eleman sayısı alınamaz.",
                                self.vars[id.0 as usize].name,
                                diger.ad()
                            ),
                        ));
                        Self::poison(span)
                    }
                }
            }
            ExprKind::TextLen(wref) => {
                let Some(id) = self.resolve_word_ref(
                    wref,
                    &[Some(Case::Genitive), None],
                    "karakter sayısı",
                    false,
                ) else {
                    return Self::poison(span);
                };
                match &self.vars[id.0 as usize].ty {
                    Ty::Metin => TExpr {
                        kind: TExprKind::TextLen(id),
                        ty: Ty::Tam,
                        span,
                    },
                    Ty::Hata => Self::poison(span),
                    diger => {
                        self.diags.push(terr(
                            "K0353",
                            span,
                            format!(
                                "`{}` bir metin değil ({}); karakter sayısı alınamaz.",
                                self.vars[id.0 as usize].name,
                                diger.ad()
                            ),
                        ));
                        Self::poison(span)
                    }
                }
            }
            ExprKind::Contains { container, item } => {
                let it = self.expr(item);
                let Some(id) = self.resolve_word_ref(
                    container,
                    &[Some(Case::Locative), None],
                    "var mı",
                    false,
                ) else {
                    return Self::poison(span);
                };
                match self.vars[id.0 as usize].ty.clone() {
                    Ty::Liste(_) => {
                        self.unify_list_elem(id, &it.ty, item.span);
                        TExpr {
                            kind: TExprKind::Contains {
                                container: id,
                                item: Box::new(it),
                            },
                            ty: Ty::Mantik,
                            span,
                        }
                    }
                    Ty::Sozluk(_, _) => {
                        self.unify_dict_key(id, &it.ty, item.span);
                        TExpr {
                            kind: TExprKind::DictContains {
                                container: id,
                                key: Box::new(it),
                            },
                            ty: Ty::Mantik,
                            span,
                        }
                    }
                    Ty::Json => {
                        if it.ty != Ty::Metin && it.ty != Ty::Hata {
                            self.diags.push(terr(
                                "K0355",
                                item.span,
                                format!(
                                    "JSON içinde aranan alan adı metin olmalı ama burada {} var.",
                                    it.ty.ad()
                                ),
                            ));
                        }
                        TExpr {
                            kind: TExprKind::JsonContains {
                                container: id,
                                key: Box::new(it),
                            },
                            ty: Ty::Mantik,
                            span,
                        }
                    }
                    Ty::Metin => {
                        if it.ty != Ty::Metin && it.ty != Ty::Hata {
                            self.diags.push(terr(
                                "K0353",
                                item.span,
                                format!(
                                    "Metin içinde aranan değer metin olmalı ama burada {} var.",
                                    it.ty.ad()
                                ),
                            ));
                        }
                        TExpr {
                            kind: TExprKind::TextContains {
                                container: id,
                                needle: Box::new(it),
                            },
                            ty: Ty::Mantik,
                            span,
                        }
                    }
                    Ty::Hata => Self::poison(span),
                    diger => {
                        self.diags.push(terr(
                            "K0326",
                            span,
                            format!(
                                "`{}` bir liste, sözlük veya metin değil ({}); `var mı` sorulamaz.",
                                self.vars[id.0 as usize].name,
                                diger.ad()
                            ),
                        ));
                        Self::poison(span)
                    }
                }
            }
            ExprKind::TextStartsWith { text, prefix } => {
                let t = self.expr(text);
                let p = self.expr(prefix);
                if t.ty != Ty::Metin && t.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        text.span,
                        format!(
                            "`ile başlıyor` yalnızca metinle kullanılır ama burada {} var.",
                            t.ty.ad()
                        ),
                    ));
                }
                if p.ty != Ty::Metin && p.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        prefix.span,
                        format!("Aranan önek metin olmalı ama burada {} var.", p.ty.ad()),
                    ));
                }
                TExpr {
                    kind: TExprKind::TextStartsWith {
                        text: Box::new(t),
                        prefix: Box::new(p),
                    },
                    ty: Ty::Mantik,
                    span,
                }
            }
            ExprKind::TextEndsWith { text, suffix } => {
                let t = self.expr(text);
                let s_ex = self.expr(suffix);
                if t.ty != Ty::Metin && t.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        text.span,
                        format!(
                            "`ile bitiyor` yalnızca metinle kullanılır ama burada {} var.",
                            t.ty.ad()
                        ),
                    ));
                }
                if s_ex.ty != Ty::Metin && s_ex.ty != Ty::Hata {
                    self.diags.push(terr(
                        "K0353",
                        suffix.span,
                        format!("Aranan sonek metin olmalı ama burada {} var.", s_ex.ty.ad()),
                    ));
                }
                TExpr {
                    kind: TExprKind::TextEndsWith {
                        text: Box::new(t),
                        suffix: Box::new(s_ex),
                    },
                    ty: Ty::Mantik,
                    span,
                }
            }
            ExprKind::TextSlice { text, start, end } => {
                let Some(id) = self.resolve_word_ref(
                    text,
                    &[Some(Case::Genitive), None],
                    "metin dilimi",
                    false,
                ) else {
                    return Self::poison(span);
                };
                if self.vars[id.0 as usize].ty != Ty::Metin
                    && self.vars[id.0 as usize].ty != Ty::Hata
                {
                    self.diags.push(terr(
                        "K0353",
                        span,
                        format!(
                            "`{}` bir metin değil ({}); karakter dilimi alınamaz.",
                            self.vars[id.0 as usize].name,
                            self.vars[id.0 as usize].ty.ad()
                        ),
                    ));
                }
                let s_ex = self.expr(start);
                let e_ex = self.expr(end);
                TExpr {
                    kind: TExprKind::TextSlice {
                        text: id,
                        start: Box::new(s_ex),
                        end: Box::new(e_ex),
                    },
                    ty: Ty::Metin,
                    span,
                }
            }
            ExprKind::Var(id) => match self.lookup(&id.key) {
                Some(b) => {
                    let (vid, ty) = (b.id, self.vars[b.id.0 as usize].ty.clone());
                    TExpr {
                        kind: TExprKind::Var(vid),
                        ty,
                        span,
                    }
                }
                None => {
                    if let Some(cap) = self.try_capture_read(&id.key, span) {
                        cap
                    } else {
                        self.undefined(id, false);
                        Self::poison(span)
                    }
                }
            },
            ExprKind::Closure { params, body } => self.check_closure(params, body, None, span),
            ExprKind::FuncRef { name, type_args } => {
                self.check_func_ref(name, type_args, None, span)
            }
            ExprKind::Unary(UnOp::Neg, inner) => {
                let v = self.expr(inner);
                if v.ty == Ty::Hata {
                    return Self::poison(span);
                }
                if !v.ty.sayisal() {
                    self.diags.push(terr(
                        "K0312",
                        span,
                        format!(
                            "Eksi işareti yalnızca sayılara uygulanır ama burada {} var.",
                            v.ty.ad()
                        ),
                    ));
                    return Self::poison(span);
                }
                let ty = v.ty.clone();
                TExpr {
                    kind: TExprKind::Neg(Box::new(v)),
                    ty,
                    span,
                }
            }
            ExprKind::Unary(UnOp::Not, inner) => {
                let v = self.expr(inner);
                if v.ty == Ty::Hata {
                    return Self::poison(span);
                }
                if v.ty != Ty::Mantik {
                    self.diags.push(terr(
                        "K0313",
                        span,
                        format!("`değil` yalnızca doğru/yanlış değerlerine uygulanır ama burada {} var.", v.ty.ad()),
                    ));
                    return Self::poison(span);
                }
                TExpr {
                    kind: TExprKind::Not(Box::new(v)),
                    ty: Ty::Mantik,
                    span,
                }
            }
            ExprKind::Binary(op, l, r) => self.binary(*op, l, r, span),
            ExprKind::Compare(op, l, r) => {
                let (l, r) = (self.expr(l), self.expr(r));
                if l.ty == Ty::Hata || r.ty == Ty::Hata {
                    return Self::poison(span);
                }
                if matches!(l.ty, Ty::Is { .. }) || matches!(r.ty, Ty::Is { .. }) {
                    self.diags.push(terr(
                        "K0393",
                        span,
                        "İş (closure) değerleri `eşit mi` veya `farklı mı` ile karşılaştırılamaz.",
                    ));
                    return Self::poison(span);
                }
                let (l, r, oty) = if l.ty.sayisal() && r.ty.sayisal() {
                    if l.ty == r.ty {
                        let t = l.ty.clone();
                        (l, r, t)
                    } else {
                        (Self::widen(l), Self::widen(r), Ty::Ondalik)
                    }
                } else if l.ty == Ty::Mantik
                    && r.ty == Ty::Mantik
                    && matches!(op, CmpOp::Eq | CmpOp::Ne)
                {
                    (l, r, Ty::Mantik)
                } else if l.ty == Ty::Metin
                    && r.ty == Ty::Metin
                    && matches!(op, CmpOp::Eq | CmpOp::Ne)
                {
                    (l, r, Ty::Metin)
                } else if (matches!(l.ty, Ty::Liste(_))
                    || matches!(l.ty, Ty::Sozluk(_, _))
                    || matches!(l.ty, Ty::Kayit(_))
                    || matches!(l.ty, Ty::Enum(_)))
                    && l.ty == r.ty
                    && matches!(op, CmpOp::Eq | CmpOp::Ne)
                {
                    let t = l.ty.clone();
                    (l, r, t)
                } else {
                    self.diags.push(terr(
                        "K0315",
                        span,
                        format!("{} ile {} karşılaştırılamaz.", l.ty.ad(), r.ty.ad()),
                    ));
                    return Self::poison(span);
                };
                TExpr {
                    kind: TExprKind::Cmp(*op, oty, Box::new(l), Box::new(r)),
                    ty: Ty::Mantik,
                    span,
                }
            }
            ExprKind::FieldAccess { target, chain } => {
                let Some(var_id) =
                    self.resolve_word_ref(target, &[Some(Case::Genitive)], "alan okuma", false)
                else {
                    return Self::poison(span);
                };
                let start_ty = self.vars[var_id.0 as usize].ty.clone();
                let Some(path) = self.resolve_field_chain(&start_ty, chain, span) else {
                    return Self::poison(span);
                };
                let mut cur = TExpr {
                    kind: TExprKind::Var(var_id),
                    ty: start_ty,
                    span,
                };
                for (_, fidx, fty) in path {
                    cur = TExpr {
                        kind: TExprKind::RecordFieldGet {
                            target: Box::new(cur),
                            field_idx: fidx,
                            field_ty: fty.clone(),
                        },
                        ty: fty,
                        span,
                    };
                }
                cur
            }
            ExprKind::EnumInit {
                module,
                enum_type,
                type_args,
                variant,
                args,
            } => self
                .check_enum_expr(module.as_ref(), enum_type, type_args, variant, args, span)
                .unwrap_or_else(|| Self::poison(span)),
        }
    }

    fn binary(&mut self, op: BinOp, l: &Expr, r: &Expr, span: Span) -> TExpr {
        let (l, r) = (self.expr(l), self.expr(r));
        if l.ty == Ty::Hata || r.ty == Ty::Hata {
            return Self::poison(span);
        }
        let mk = |op: TBin, l: TExpr, r: TExpr, ty: Ty| TExpr {
            kind: TExprKind::Bin(op, Box::new(l), Box::new(r)),
            ty,
            span,
        };
        match op {
            BinOp::And | BinOp::Or => {
                if l.ty != Ty::Mantik || r.ty != Ty::Mantik {
                    let bad = if l.ty != Ty::Mantik { &l.ty } else { &r.ty };
                    self.diags.push(terr(
                        "K0316",
                        span,
                        format!(
                            "`ve`/`veya` yalnızca doğru/yanlış değerlerini birleştirir ama burada {} var.",
                            bad.ad()
                        ),
                    ));
                    return Self::poison(span);
                }
                mk(
                    if op == BinOp::And {
                        TBin::And
                    } else {
                        TBin::Or
                    },
                    l,
                    r,
                    Ty::Mantik,
                )
            }
            BinOp::Add | BinOp::Sub | BinOp::Mul | BinOp::Div => {
                if l.ty == Ty::Metin && r.ty == Ty::Metin && op == BinOp::Add {
                    return TExpr {
                        kind: TExprKind::TextConcat(Box::new(l), Box::new(r)),
                        ty: Ty::Metin,
                        span,
                    };
                }
                if !l.ty.sayisal() || !r.ty.sayisal() {
                    let msg = if (l.ty == Ty::Metin) != (r.ty == Ty::Metin) && op == BinOp::Add {
                        "Bir metin ile bir sayıyı toplamaya çalışıyorsun. Metne değer eklemek için `\"yaş: {yaş}\"` biçimini kullanabilirsin.".to_string()
                    } else {
                        format!(
                            "Bu işlem yalnızca sayılarla yapılır ama burada {} ve {} var.",
                            l.ty.ad(),
                            r.ty.ad()
                        )
                    };
                    self.diags.push(terr("K0318", span, msg));
                    return Self::poison(span);
                }
                match (op, &l.ty, &r.ty) {
                    (BinOp::Div, _, _) => {
                        mk(TBin::Div, Self::widen(l), Self::widen(r), Ty::Ondalik)
                    }
                    (_, Ty::Tam, Ty::Tam) => {
                        let o = match op {
                            BinOp::Add => TBin::Add,
                            BinOp::Sub => TBin::Sub,
                            _ => TBin::Mul,
                        };
                        mk(o, l, r, Ty::Tam)
                    }
                    _ => {
                        let o = match op {
                            BinOp::Add => TBin::Add,
                            BinOp::Sub => TBin::Sub,
                            _ => TBin::Mul,
                        };
                        mk(o, Self::widen(l), Self::widen(r), Ty::Ondalik)
                    }
                }
            }
            BinOp::FloorDiv | BinOp::Rem => {
                if l.ty != Ty::Tam || r.ty != Ty::Tam {
                    self.diags.push(terr(
                        "K0319",
                        span,
                        "`//` ve `%` işlemleri bu sürümde yalnızca tam sayılarla çalışıyor. Ondalıklı bölme için `/` kullan.",
                    ));
                    return Self::poison(span);
                }
                mk(
                    if op == BinOp::FloorDiv {
                        TBin::FloorDiv
                    } else {
                        TBin::Rem
                    },
                    l,
                    r,
                    Ty::Tam,
                )
            }
        }
    }
}

#[derive(Clone, Debug)]
enum MatPat {
    Wild,
    Ctor {
        enum_id: u32,
        tag: u16,
        arity: usize,
        sub: Vec<MatPat>,
    },
}

fn specialize_row(row: &[MatPat], tag: u16, arity: usize) -> Option<Vec<MatPat>> {
    match &row[0] {
        MatPat::Ctor { tag: t, sub, .. } => {
            if *t == tag {
                let mut out = Vec::with_capacity(arity + row.len() - 1);
                out.extend(sub.iter().cloned());
                out.extend(row[1..].iter().cloned());
                Some(out)
            } else {
                None
            }
        }
        MatPat::Wild => {
            let mut out = Vec::with_capacity(arity + row.len() - 1);
            out.extend(std::iter::repeat_n(MatPat::Wild, arity));
            out.extend(row[1..].iter().cloned());
            Some(out)
        }
    }
}

fn specialize_matrix(rows: &[Vec<MatPat>], tag: u16, arity: usize) -> Vec<Vec<MatPat>> {
    rows.iter()
        .filter_map(|r| specialize_row(r, tag, arity))
        .collect()
}

fn default_matrix(rows: &[Vec<MatPat>]) -> Vec<Vec<MatPat>> {
    rows.iter()
        .filter_map(|r| match &r[0] {
            MatPat::Wild => Some(r[1..].to_vec()),
            MatPat::Ctor { .. } => None,
        })
        .collect()
}

fn is_useful(rows: &[Vec<MatPat>], row: &[MatPat], col_tys: &[Ty], enums: &[EnumSchema]) -> bool {
    if row.is_empty() {
        return rows.is_empty();
    }
    match &row[0] {
        MatPat::Ctor {
            enum_id,
            tag,
            arity,
            sub,
        } => {
            let spec = specialize_matrix(rows, *tag, *arity);
            let mut next_row = Vec::with_capacity(*arity + row.len() - 1);
            next_row.extend(sub.iter().cloned());
            next_row.extend(row[1..].iter().cloned());

            let schema = &enums[*enum_id as usize];
            let v_schema = &schema.variants[*tag as usize];
            let mut next_tys = Vec::with_capacity(*arity + col_tys.len() - 1);
            next_tys.extend(v_schema.fields.iter().map(|f| f.ty.clone()));
            next_tys.extend(col_tys[1..].iter().cloned());

            is_useful(&spec, &next_row, &next_tys, enums)
        }
        MatPat::Wild => {
            if let Ty::Enum(eid) = col_tys[0] {
                let schema = &enums[eid as usize];
                let mut seen_tags = vec![false; schema.variants.len()];
                for r in rows {
                    if let MatPat::Ctor { tag, .. } = r[0] {
                        seen_tags[tag as usize] = true;
                    }
                }
                if seen_tags.iter().all(|&b| b) {
                    for v in &schema.variants {
                        let arity = v.fields.len();
                        let spec = specialize_matrix(rows, v.tag, arity);
                        let mut next_row = Vec::with_capacity(arity + row.len() - 1);
                        next_row.extend(std::iter::repeat_n(MatPat::Wild, arity));
                        next_row.extend(row[1..].iter().cloned());

                        let mut next_tys = Vec::with_capacity(arity + col_tys.len() - 1);
                        next_tys.extend(v.fields.iter().map(|f| f.ty.clone()));
                        next_tys.extend(col_tys[1..].iter().cloned());

                        if is_useful(&spec, &next_row, &next_tys, enums) {
                            return true;
                        }
                    }
                    false
                } else {
                    let def = default_matrix(rows);
                    is_useful(&def, &row[1..], &col_tys[1..], enums)
                }
            } else {
                let def = default_matrix(rows);
                is_useful(&def, &row[1..], &col_tys[1..], enums)
            }
        }
    }
}

fn find_missing(rows: &[Vec<MatPat>], col_tys: &[Ty], enums: &[EnumSchema]) -> Option<Vec<MatPat>> {
    if col_tys.is_empty() {
        return if rows.is_empty() { Some(vec![]) } else { None };
    }
    if let Ty::Enum(eid) = col_tys[0] {
        let schema = &enums[eid as usize];
        let mut seen_tags = vec![false; schema.variants.len()];
        for r in rows {
            if let MatPat::Ctor { tag, .. } = r[0] {
                seen_tags[tag as usize] = true;
            }
        }
        if seen_tags.iter().all(|&b| b) {
            for v in &schema.variants {
                let arity = v.fields.len();
                let spec = specialize_matrix(rows, v.tag, arity);
                let mut next_tys = Vec::with_capacity(arity + col_tys.len() - 1);
                next_tys.extend(v.fields.iter().map(|f| f.ty.clone()));
                next_tys.extend(col_tys[1..].iter().cloned());
                if let Some(mut res) = find_missing(&spec, &next_tys, enums) {
                    let sub: Vec<MatPat> = res.drain(..arity).collect();
                    let mut out = Vec::with_capacity(1 + res.len());
                    out.push(MatPat::Ctor {
                        enum_id: eid,
                        tag: v.tag,
                        arity,
                        sub,
                    });
                    out.extend(res);
                    return Some(out);
                }
            }
            None
        } else {
            let def = default_matrix(rows);
            let tail = find_missing(&def, &col_tys[1..], enums)?;
            let missing_tag = seen_tags.iter().position(|&b| !b).unwrap_or(0) as u16;
            let arity = schema.variants[missing_tag as usize].fields.len();
            let mut out = Vec::with_capacity(1 + tail.len());
            out.push(MatPat::Ctor {
                enum_id: eid,
                tag: missing_tag,
                arity,
                sub: vec![MatPat::Wild; arity],
            });
            out.extend(tail);
            Some(out)
        }
    } else {
        let def = default_matrix(rows);
        let tail = find_missing(&def, &col_tys[1..], enums)?;
        let mut out = Vec::with_capacity(1 + tail.len());
        out.push(MatPat::Wild);
        out.extend(tail);
        Some(out)
    }
}

fn format_mat_pat(pat: &MatPat, enums: &[EnumSchema]) -> String {
    match pat {
        MatPat::Wild => "_".to_string(),
        MatPat::Ctor {
            enum_id, tag, sub, ..
        } => {
            let schema = &enums[*enum_id as usize];
            let v = &schema.variants[*tag as usize];
            if sub.is_empty() {
                format!("{}::{}", schema.name, v.name)
            } else {
                let args: Vec<String> = sub.iter().map(|s| format_mat_pat(s, enums)).collect();
                format!("{}::{}({})", schema.name, v.name, args.join(", "))
            }
        }
    }
}

fn collect_missing_witnesses(
    rows: &[Vec<MatPat>],
    scrut_ty: &Ty,
    enums: &[EnumSchema],
) -> Vec<String> {
    let mut work_rows = rows.to_vec();
    let mut out = Vec::new();
    let tys = [scrut_ty.clone()];
    for _ in 0..8 {
        let Some(witness) = find_missing(&work_rows, &tys, enums) else {
            break;
        };
        if let Some(p) = witness.into_iter().next() {
            out.push(format_mat_pat(&p, enums));
            work_rows.push(vec![p]);
        } else {
            break;
        }
    }
    out
}
