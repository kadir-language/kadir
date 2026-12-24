//! KADİR AST'si. Her düğüm kendi anlamını taşır ve kaynak konumunu saklar.

use kadir_diagnostics::Span;

#[derive(Clone, Debug, PartialEq)]
pub struct Ident {
    /// Kaynakta yazıldığı gibi (hata mesajlarında bu görünür).
    pub text: String,
    /// NFC + Türkçe küçültme anahtarı (karşılaştırma bununla yapılır).
    pub key: String,
    pub span: Span,
}

/// Ek almış olabilecek değişken başvurusu (yalın, kesmesiz ekli, kesmeli ekli).
#[derive(Clone, Debug, PartialEq)]
pub enum WordRef {
    /// Kesmesiz sözcük: yalın ad veya ekli ad (`sayıyı`, `bakiye`).
    Word(Ident),
    /// Kesmeli sözcük: `kitap'ı`, `oyuncu1'i`.
    Apostrophe {
        word: Ident,
        suffix: String,
        span: Span,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub enum TemplatePart {
    Lit(String),
    Var(Ident),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnOp {
    Neg,
    Not,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    /// `/` — her zaman ondalıklı bölme.
    Div,
    /// `//` — aşağı yuvarlayan tam bölme.
    FloorDiv,
    /// `%` — bölenin işaretini taşıyan kalan.
    Rem,
    And,
    Or,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    Gt,
    Lt,
    Ge,
    Le,
    Eq,
    Ne,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Expr {
    pub kind: ExprKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ExprKind {
    Int(i64),
    Float(f64),
    Str(String),
    Template(Vec<TemplatePart>),
    Bool(bool),
    Var(Ident),
    EmptyList,
    EmptyDict,
    EmptyJsonObj,
    EmptyJsonArr,
    JsonValid(Box<Expr>),
    HttpReqBody,
    HttpReqPath,
    GuiReadInput(Box<Expr>),
    GameKeyDown(Box<Expr>),
    GameCollide(String, String),
    GameDeltaTime,
    ListLit(Vec<Expr>),
    Index {
        target: Box<Expr>,
        index: Box<Expr>,
    },
    ListLen(WordRef),
    TextLen(WordRef),
    Contains {
        container: WordRef,
        item: Box<Expr>,
    },
    TextStartsWith {
        text: Box<Expr>,
        prefix: Box<Expr>,
    },
    TextEndsWith {
        text: Box<Expr>,
        suffix: Box<Expr>,
    },
    TextSlice {
        text: WordRef,
        start: Box<Expr>,
        end: Box<Expr>,
    },
    MonotonicMs,
    Unary(UnOp, Box<Expr>),
    Binary(BinOp, Box<Expr>, Box<Expr>),
    Compare(CmpOp, Box<Expr>, Box<Expr>),
    /// `kadir'in adı` veya `kadir'in adresinin şehri`
    FieldAccess {
        target: WordRef,
        chain: Vec<WordRef>,
    },
    /// `[MODÜL::]DURUM::VARYANT[(arg1, ...)]`
    /// `AD[T] işi` (birinci sınıf iş değeri)
    FuncRef {
        name: Ident,
        type_args: Vec<TypeExpr>,
    },
    /// `bir iş olarak PARAM_LİSTESİ alıp ...`
    Closure {
        params: Vec<ClosureParam>,
        body: ClosureBody,
    },
    EnumInit {
        module: Option<Ident>,
        enum_type: Ident,
        type_args: Vec<TypeExpr>,
        variant: Ident,
        args: Vec<EnumArgInit>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClosureParam {
    pub name: Ident,
    pub ty: Option<TypeExpr>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum ClosureBody {
    Single(Box<Expr>),
    Block(Vec<Stmt>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumArgInit {
    pub name: Option<Ident>,
    pub value: Expr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct EnumVariantDef {
    pub name: Ident,
    pub fields: Vec<RecordFieldDef>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum TypeExpr {
    Tam,
    Ondalik,
    Metin,
    Mantik,
    Liste(Box<TypeExpr>),
    Sozluk(Box<TypeExpr>, Box<TypeExpr>),
    Kayit {
        module: Option<Ident>,
        name: Ident,
    },
    Applied {
        module: Option<Ident>,
        name: Ident,
        args: Vec<TypeExpr>,
    },
    Func {
        params: Vec<TypeExpr>,
        ret: Option<Box<TypeExpr>>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecordFieldDef {
    pub name: Ident,
    pub ty: TypeExpr,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum RecordFieldInitValue {
    Expr(Expr),
    Nested {
        module: Option<Ident>,
        record_type: Ident,
        fields: Vec<RecordFieldInit>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct RecordFieldInit {
    pub field_ref: WordRef,
    pub value: RecordFieldInitValue,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportKind {
    Func,
    Record,
}

#[derive(Clone, Debug, PartialEq)]
pub struct IfArm {
    pub cond: Expr,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchFieldPat {
    pub field_name: Option<Ident>,
    pub pattern: Pattern,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PatternKind {
    Wildcard,
    Bind(Ident),
    EnumVariant {
        module: Option<Ident>,
        enum_type: Ident,
        type_args: Vec<TypeExpr>,
        variant: Ident,
        args: Vec<MatchFieldPat>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pattern {
    pub kind: PatternKind,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MatchArm {
    pub pattern: Pattern,
    pub body: Vec<Stmt>,
    pub span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stmt {
    pub kind: StmtKind,
    pub span: Span,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AskKind {
    Metin,
    Tam,
    Ondalik,
    Mantik,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FuncParam {
    pub name: Ident,
    pub ty: Option<TypeExpr>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum StmtKind {
    /// `[sabit|değişken] AD İFADE olsun.` — yalnızca yeni değişken.
    Define {
        name: Ident,
        value: Expr,
        is_const: bool,
    },
    /// `AD artık İFADE olsun.` — yalnızca güncelleme.
    Update {
        name: Ident,
        value: Expr,
    },
    /// `AD(belirtme/yalın) MİKTAR artır/azalt.`
    Adjust {
        target: WordRef,
        amount: Expr,
        subtract: bool,
    },
    /// `İFADE de.`
    Say(Expr),
    /// `KOŞUL? öyleyse: … [yoksa KOŞUL? öyleyse: …]* [değilse: …] tamamdır.`
    If {
        arms: Vec<IfArm>,
        otherwise: Option<Vec<Stmt>>,
    },
    /// `İFADE eşle: DESEN => DEYİMLER ... tamamdır.`
    Match {
        scrutinee: Expr,
        arms: Vec<MatchArm>,
    },
    ListFilter {
        target: WordRef,
        pred: Expr,
        result_var: Ident,
    },
    ListMap {
        target: WordRef,
        mapper: Expr,
        result_var: Ident,
    },
    ListFold {
        target: WordRef,
        init: Expr,
        folder: Expr,
        result_var: Ident,
    },
    /// `İFADE kere şunu yap: … tamamdır.`
    RepeatCount {
        count: Expr,
        body: Vec<Stmt>,
    },
    /// `KOŞUL olduğu/olmadığı sürece şunu yap: … tamamdır.`
    RepeatWhile {
        cond: Expr,
        body: Vec<Stmt>,
    },
    /// `döngüden çık.`
    Break,
    /// `sonrakine geç.`
    Continue,
    /// `AD(yönelme) İFADE ekle.`
    ListPush {
        target: WordRef,
        item: Expr,
    },
    /// `AD(ayrılma) İFADE çıkar.`
    ListRemoveVal {
        target: WordRef,
        item: Expr,
    },
    /// `AD(ilgi) SIRA elemanını çıkar.`
    ListRemoveAt {
        target: WordRef,
        index: Expr,
    },
    /// `AD(ilgi) SIRA elemanı DEĞER olsun.`
    ListSetAt {
        target: WordRef,
        index: Expr,
        value: Expr,
    },
    /// `AD[İNDEX] DEĞER olsun.`
    IndexAssign {
        target: Ident,
        index: Expr,
        value: Expr,
    },
    /// `AD(belirtme) [büyükten küçüğe] sırala.`
    ListSort {
        target: WordRef,
        descending: bool,
    },
    /// `AD(belirtme) boşalt.`
    ListClear {
        target: WordRef,
    },
    /// `AD(ilgi) her birini V olarak aklında tut: … tamamdır.`
    /// veya sözlük için `AD(ilgi) her birini K ve V olarak aklında tut: … tamamdır.`
    ForEach {
        container: WordRef,
        var: Ident,
        val_var: Option<Ident>,
        body: Vec<Stmt>,
    },
    /// `"..." diye sor, cevabı AD olarak [tam sayı biçiminde] aklında tut.`
    Ask {
        prompt: Expr,
        target: Ident,
        kind: AskKind,
    },
    /// `AD[T, H] diye bir iş oluştur: [P1 T değeri al.] ... tamamdır.`
    FuncDef {
        name: Ident,
        type_params: Vec<Ident>,
        params: Vec<FuncParam>,
        body: Vec<Stmt>,
    },
    /// `[MODÜL kütüphanesindeki] AD[T] işini [A1 ve A2 ile] yap[, sonucu X olarak aklında tut].`
    FuncCall {
        module: Option<Ident>,
        name: Ident,
        type_args: Vec<TypeExpr>,
        args: Vec<Expr>,
        /// `Some((hedef_ad, yeni_mi))`: şimdilik `sonucu X olarak aklında tut` her zaman yeni veya varsa günceller?
        /// Dil kılavuzu: `sonucu X olarak aklında tut` (yeni değişken; varsa `artık` olmadan HATA veya güncelleme: D-02 uyumu -> yeni değişken).
        result_into: Option<Ident>,
    },
    /// `İFADE sonucunu geri ver.` | `işten çık.`
    Return(Option<Expr>),
    /// `şunu dene: ... bir hata çıkarsa, hatayı AD olarak aklında tut: ... tamamdır.`
    Try {
        try_body: Vec<Stmt>,
        err_var: Ident,
        catch_body: Vec<Stmt>,
    },
    /// `"..." dosyasını oku, içeriğini AD olarak aklında tut.`
    FileRead {
        path: Expr,
        target: Ident,
    },
    /// `İÇERİK YOL dosyasına yaz.` / `sonuna ekle.`
    FileWrite {
        content: WordRef,
        path: Expr,
        append: bool,
    },
    /// `YOL dosyasını sil.` / `klasörünü sil.`
    PathDelete {
        path: Expr,
        is_dir: bool,
    },
    /// `KAYNAK dosyasını HEDEF konumuna kopyala.`
    FileCopy {
        src: Expr,
        dst: Expr,
    },
    /// `ESKİ dosyasının adını YENİ yap.`
    FileRename {
        old: Expr,
        new: Expr,
    },
    /// `YOL klasörünü oluştur.`
    DirCreate {
        path: Expr,
    },
    /// `YOL klasörünün içindekileri listele, sonucu AD olarak aklında tut.`
    DirList {
        path: Expr,
        target: Ident,
    },
    /// `AD [metnini] büyük/küçük harfe çevir.` / `AD [metninin] boşluklarını temizle.`
    TextTransform {
        target: WordRef,
        kind: TextTransformKind,
    },
    /// `AD içindeki ESKİ yerine YENİ koy.`
    TextReplace {
        target: WordRef,
        old: Expr,
        new: Expr,
    },
    /// `AD [metnini] AYIRAÇ ile böl, sonucu SONUC olarak aklında tut.`
    TextSplit {
        target: WordRef,
        sep: Expr,
        result: Ident,
    },
    /// `şu anki tarihi/saati/zaman dilimini AD olarak aklında tut.`
    NowTime {
        kind: NowTimeKind,
        target: Ident,
    },
    /// `TARİH N gün ekle, sonucu AD olarak aklında tut.` / `SAAT N saat ekle, sonucu AD olarak aklında tut.`
    TimeAdd {
        target: WordRef,
        amount: Expr,
        is_hours: bool,
        result: Ident,
    },
    /// `T1 ile T2 arasındaki gün farkını AD olarak aklında tut.`
    DateDiff {
        t1: Expr,
        t2: Expr,
        result: Ident,
    },
    /// `METİN [metnini] JSON olarak çöz, [sonucu] AD olarak aklında tut.`
    JsonParse {
        text: Expr,
        target: Ident,
    },
    /// `AD metne çevir, [sonucu] S olarak aklında tut.`
    JsonStringify {
        json: WordRef,
        target: Ident,
    },
    /// `"URL" adresine [GOVDE ile] GET/POST/... isteği gönder, yanıtı AD olarak aklında tut.`
    HttpRequest {
        method: String,
        url: Expr,
        body: Option<Expr>,
        is_json: bool,
        target: Ident,
    },
    /// `CEVAP durum kodunu / içeriğini AD olarak aklında tut.`
    HttpRespField {
        resp: WordRef,
        is_status: bool,
        target: Ident,
    },
    /// `web sunucusu oluştur.`
    HttpServerNew,
    /// `"/yol" adresine GET/POST/... isteği geldiğinde: ... tamamdır.`
    HttpRoute {
        method: String,
        path: String,
        body: Vec<Stmt>,
    },
    /// `[DURUM durumuyla] YANIT yanıtını gönder.`
    HttpReply {
        status: Option<Expr>,
        body: Expr,
    },
    /// `web sunucusunu PORT numaralı kapıda [arka planda] başlat[, kapıyı AD olarak aklında tut].`
    HttpServe {
        port: Expr,
        port_out: Option<Ident>,
    },
    /// `web sunucusunu durdur.`
    HttpServerStop,
    /// `"ws://..." adresine WebSocket bağlantısı kur, bağlantıyı AD olarak aklında tut.`
    WsConnect {
        url: Expr,
        target: Ident,
    },
    /// `WS bağlantısına MESAJ gönder.`
    WsSend {
        conn: WordRef,
        msg: Expr,
    },
    /// `WS bağlantısından mesaj al, sonucu AD olarak aklında tut.`
    WsRecv {
        conn: WordRef,
        target: Ident,
    },
    /// `WS bağlantısını kapat.`
    WsClose {
        conn: WordRef,
    },
    /// `veritabanına "uygulama.db" dosyası üzerinden bağlan, bağlantıyı AD olarak aklında tut.`
    DbConnect {
        path: Expr,
        target: Ident,
    },
    /// `DB üzerinde SQL [PARAMS parametreleriyle] çalıştır.`
    DbExec {
        db: WordRef,
        sql: Expr,
        params: Option<Expr>,
    },
    /// `DB üzerinde SQL [PARAMS parametreleriyle] sorgula, sonucu AD olarak aklında tut.`
    DbQuery {
        db: WordRef,
        sql: Expr,
        params: Option<Expr>,
        target: Ident,
    },
    /// `DB üzerinde işlemi başlat/onayla/geri al.`
    DbTx {
        db: WordRef,
        op: DbTxOp,
    },
    /// `DB veritabanını kapat.`
    DbClose {
        db: WordRef,
    },
    /// `bir masaüstü/mobil uygulaması oluştur: ... tamamdır.`
    GuiApp {
        name: Option<Expr>,
        body: Vec<Stmt>,
    },
    /// `başlığı X olsun.` / `uygulamanın adını X yap.`
    GuiWindowProp {
        title: Option<Expr>,
        width: Option<Expr>,
        height: Option<Expr>,
    },
    /// `X yazısı ekle.` / `X düğmesi ekle.` / `X onay kutusu ekle.`
    GuiAddWidget {
        kind: GuiWidgetKind,
        text: Expr,
        hint: Option<Expr>,
    },
    /// `ETİKET düğmesine tıklandığında: ... tamamdır.`
    GuiOnClick {
        button: Expr,
        body: Vec<Stmt>,
    },
    /// `uygulama açıldığında / arka plana geçtiğinde / tekrar açıldığında / kapatıldığında: ... tamamdır.`
    GuiLifecycle {
        kind: GuiLifecycleKind,
        body: Vec<Stmt>,
    },
    /// `X mesajını göster.`
    GuiMessage(Expr),
    /// `pencereyi göster.` / `uygulamayı başlat.`
    GuiRun,
    /// `bir oyun oluştur: ... tamamdır.`
    GameApp(Vec<Stmt>),
    /// `pencerenin başlığı/genişliği/yüksekliği ... olsun.`
    GameWindowProp {
        title: Option<Expr>,
        width: Option<Expr>,
        height: Option<Expr>,
    },
    /// `AD oluştur: konumu X ve Y olsun. boyutu W ve H olsun. rengi R olsun. tamamdır.`
    GameEntity {
        name: String,
        x: Box<Expr>,
        y: Box<Expr>,
        w: Box<Expr>,
        h: Box<Expr>,
        color: Box<Expr>,
    },
    /// `oyun her karede: ... tamamdır.`
    GameLoop(Vec<Stmt>),
    /// `ekranı RENK renkle temizle.`
    GameClear(Expr),
    /// `AD'ı çiz.`
    GameDrawEntity(String),
    /// `METİN yazısını ekrana çiz.`
    GameDrawText {
        text: Expr,
        x: Option<Expr>,
        y: Option<Expr>,
    },
    /// `AD'ı sağa/sola/yukarı/aşağı doğru MİKTAR kadar hareket ettir.`
    GameMoveEntity {
        name: String,
        dir: GameDir,
        amount: Expr,
    },
    /// `SES sesini çal.`
    GamePlaySound(Expr),
    /// `oyunu başlat.` / `oyunu durdur.`
    GameStart,
    GameStop,
    /// `AD[T, H] diye bir tür tanımla: ... tamamdır.`
    RecordDef {
        name: Ident,
        type_params: Vec<Ident>,
        fields: Vec<RecordFieldDef>,
    },
    /// `AD diye [bir | MODÜL kütüphanesindeki] TÜR[T] oluştur: ... tamamdır.`
    RecordCreate {
        var: Ident,
        module: Option<Ident>,
        record_type: Ident,
        type_args: Vec<TypeExpr>,
        fields: Vec<RecordFieldInit>,
    },
    /// `kadir'in [adresinin ...] alanı artık DEĞER olsun.`
    FieldUpdate {
        target: WordRef,
        chain: Vec<WordRef>,
        value: Expr,
    },
    /// `YOL kütüphanesini [TAKMA_AD olarak] kullan.`
    ModuleUse {
        path: String,
        name: Ident,
        quoted: bool,
    },
    /// `AD işini/türünü dışarıya aç.`
    Export {
        kind: ExportKind,
        name: Ident,
    },
    /// `durum AD[T, H]: ... tamamdır.`
    EnumDef {
        name: Ident,
        type_params: Vec<Ident>,
        variants: Vec<EnumVariantDef>,
    },
    /// `AD, [MODÜL kütüphanesindeki] DURUM'un VARYANT durumunu oluştur[: ... tamamdır. | .]`
    EnumCreate {
        var: Ident,
        module: Option<Ident>,
        enum_type: Ident,
        variant: Ident,
        fields: Vec<RecordFieldInit>,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameDir {
    Right,
    Left,
    Up,
    Down,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuiWidgetKind {
    Label,
    Button,
    TextInput,
    Checkbox,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GuiLifecycleKind {
    OnOpen,
    OnBackground,
    OnResume,
    OnClose,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DbTxOp {
    Begin,
    Commit,
    Rollback,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTransformKind {
    Upper,
    Lower,
    Trim,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NowTimeKind {
    Date,
    Time,
    TimeZone,
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Program {
    pub stmts: Vec<Stmt>,
}
