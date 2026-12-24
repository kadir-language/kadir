//! IR doğrulayıcı: türler, tek atama, blok içi kullanım, hedef blokların varlığı.

use crate::*;

pub fn verify(m: &Module) -> Result<(), String> {
    for f in m.funcs.iter().chain(std::iter::once(&m.main)) {
        verify_func(m, f)?;
    }
    Ok(())
}

pub fn rpo_order(f: &Func) -> Vec<usize> {
    let mut visited = vec![false; f.blocks.len()];
    let mut post = Vec::with_capacity(f.blocks.len());
    fn dfs(bi: usize, f: &Func, visited: &mut [bool], post: &mut Vec<usize>) {
        if bi >= f.blocks.len() || visited[bi] {
            return;
        }
        visited[bi] = true;
        match &f.blocks[bi].term {
            Term::Jump(t) => dfs(t.0 as usize, f, visited, post),
            Term::Branch { then_, else_, .. } => {
                dfs(then_.0 as usize, f, visited, post);
                dfs(else_.0 as usize, f, visited, post);
            }
            Term::Return | Term::ReturnVal(_) | Term::ReturnErr => {}
        }
        post.push(bi);
    }
    dfs(0, f, &mut visited, &mut post);
    post.reverse();
    post
}

fn verify_func(m: &Module, f: &Func) -> Result<(), String> {
    let mut defined = vec![false; f.regs.len()];
    let nb = f.blocks.len() as u32;
    for bi in rpo_order(f) {
        let b = &f.blocks[bi];
        let ty_of = |r: Reg| -> Result<Ty, String> {
            f.regs
                .get(r.0 as usize)
                .copied()
                .ok_or_else(|| format!("b{bi}: r{} tanımsız yazmaç", r.0))
        };
        let use_reg = |r: Reg, want: Ty, defs: &[bool]| -> Result<(), String> {
            if !defs.get(r.0 as usize).copied().unwrap_or(false) {
                return Err(format!("b{bi}: r{} tanımlanmadan kullanıldı", r.0));
            }
            let t = ty_of(r)?;
            if t != want {
                return Err(format!("b{bi}: r{} türü {t}, beklenen {want}", r.0));
            }
            Ok(())
        };
        let use_any_heap = |r: Reg, defs: &[bool]| -> Result<(), String> {
            if !defs.get(r.0 as usize).copied().unwrap_or(false) {
                return Err(format!("b{bi}: r{} tanımlanmadan kullanıldı", r.0));
            }
            if !ty_of(r)?.is_heap() {
                return Err(format!("b{bi}: r{} heap türü olmalı", r.0));
            }
            Ok(())
        };
        let local_ty = |l: Local| -> Result<Ty, String> {
            f.locals
                .get(l.0 as usize)
                .copied()
                .ok_or_else(|| format!("b{bi}: l{} yok", l.0))
        };
        macro_rules! def {
            ($dst:expr, $ty:expr) => {{
                let t = ty_of($dst)?;
                if t != $ty {
                    return Err(format!("b{bi}: r{} türü {t}, işlem {} üretir", $dst.0, $ty));
                }
                if defined[$dst.0 as usize] {
                    return Err(format!("b{bi}: r{} birden çok kez atandı", $dst.0));
                }
                defined[$dst.0 as usize] = true;
            }};
        }
        for inst in &b.insts {
            match inst {
                Inst::ConstI { dst, .. } => def!(*dst, Ty::I64),
                Inst::ConstF { dst, .. } => def!(*dst, Ty::F64),
                Inst::ConstB { dst, .. } => def!(*dst, Ty::Bool),
                Inst::ConstStr { dst, id } => {
                    if id.0 as usize >= m.strings.len() {
                        return Err(format!("b{bi}: ${} diye metin yok", id.0));
                    }
                    def!(*dst, Ty::Str)
                }
                Inst::Bin { dst, op, a, b, .. } => {
                    let t = match op {
                        BinKind::IAdd
                        | BinKind::ISub
                        | BinKind::IMul
                        | BinKind::IFloorDiv
                        | BinKind::IRem => Ty::I64,
                        _ => Ty::F64,
                    };
                    use_reg(*a, t, &defined)?;
                    use_reg(*b, t, &defined)?;
                    def!(*dst, t)
                }
                Inst::INeg { dst, a, .. } => {
                    use_reg(*a, Ty::I64, &defined)?;
                    def!(*dst, Ty::I64)
                }
                Inst::FNeg { dst, a } => {
                    use_reg(*a, Ty::F64, &defined)?;
                    def!(*dst, Ty::F64)
                }
                Inst::IToF { dst, a } => {
                    use_reg(*a, Ty::I64, &defined)?;
                    def!(*dst, Ty::F64)
                }
                Inst::Cmp { dst, ty, a, b, .. } => {
                    use_reg(*a, *ty, &defined)?;
                    use_reg(*b, *ty, &defined)?;
                    def!(*dst, Ty::Bool)
                }
                Inst::Not { dst, a } => {
                    use_reg(*a, Ty::Bool, &defined)?;
                    def!(*dst, Ty::Bool)
                }
                Inst::Load { dst, local } => {
                    let t = local_ty(*local)?;
                    def!(*dst, t)
                }
                Inst::Store { local, src } => {
                    let t = local_ty(*local)?;
                    use_reg(*src, t, &defined)?;
                }
                Inst::CheckNonNeg { a, .. } => use_reg(*a, Ty::I64, &defined)?,
                Inst::Print { ty, src } | Inst::PrintPart { ty, src } => {
                    use_reg(*src, *ty, &defined)?;
                }
                Inst::PrintNewline => {}
                Inst::Retain { ptr } | Inst::ReleaseVal { ptr } => {
                    use_any_heap(*ptr, &defined)?;
                }
                Inst::ReleaseLocal { local } => {
                    let t = local_ty(*local)?;
                    if !t.is_heap() {
                        return Err(format!("b{bi}: l{} heap türü değil", local.0));
                    }
                }
                Inst::ListNew {
                    dst,
                    elem_kind,
                    elem_print,
                } => def!(
                    *dst,
                    Ty::List {
                        elem_kind: *elem_kind,
                        elem_print: *elem_print
                    }
                ),
                Inst::RecordNew { dst, record_id, .. } => def!(*dst, Ty::Record(*record_id)),
                Inst::EnumNew { dst, enum_id, .. } => def!(*dst, Ty::Enum(*enum_id)),
                Inst::EnumSetReg {
                    dst,
                    enum_val,
                    item,
                    item_ty,
                    ..
                } => {
                    let et = ty_of(*enum_val)?;
                    if !matches!(et, Ty::Enum(_)) {
                        return Err(format!("b{bi}: durum bekleniyordu"));
                    }
                    use_reg(*item, *item_ty, &defined)?;
                    def!(*dst, et)
                }
                Inst::EnumTag { dst, enum_val } => {
                    if !matches!(ty_of(*enum_val)?, Ty::Enum(_)) {
                        return Err(format!("b{bi}: durum bekleniyordu"));
                    }
                    if !defined[enum_val.0 as usize] {
                        return Err(format!("b{bi}: r{} tanımlanmadan kullanıldı", enum_val.0));
                    }
                    def!(*dst, Ty::I64)
                }
                Inst::EnumField {
                    dst,
                    enum_val,
                    field_ty,
                    ..
                } => {
                    if !matches!(ty_of(*enum_val)?, Ty::Enum(_)) {
                        return Err(format!("b{bi}: durum bekleniyordu"));
                    }
                    if !defined[enum_val.0 as usize] {
                        return Err(format!("b{bi}: r{} tanımlanmadan kullanıldı", enum_val.0));
                    }
                    def!(*dst, *field_ty)
                }
                Inst::RecordGet {
                    dst, rec, field_ty, ..
                } => {
                    if !matches!(ty_of(*rec)?, Ty::Record(_)) {
                        return Err(format!("b{bi}: kayıt bekleniyordu"));
                    }
                    if !defined[rec.0 as usize] {
                        return Err(format!("b{bi}: r{} tanımlanmadan kullanıldı", rec.0));
                    }
                    def!(*dst, *field_ty)
                }
                Inst::RecordSetReg {
                    dst,
                    rec,
                    item,
                    item_ty,
                    ..
                } => {
                    let rt = ty_of(*rec)?;
                    if !matches!(rt, Ty::Record(_)) {
                        return Err(format!("b{bi}: kayıt bekleniyordu"));
                    }
                    use_reg(*item, *item_ty, &defined)?;
                    def!(*dst, rt)
                }
                Inst::RecordUnique {
                    dst,
                    rec,
                    record_id,
                } => {
                    if !matches!(ty_of(*rec)?, Ty::Record(_)) {
                        return Err(format!("b{bi}: kayıt bekleniyordu"));
                    }
                    def!(*dst, Ty::Record(*record_id))
                }
                Inst::RecordOpenChild {
                    dst,
                    parent,
                    child_record_id,
                    ..
                } => {
                    if !matches!(ty_of(*parent)?, Ty::Record(_)) {
                        return Err(format!("b{bi}: kayıt bekleniyordu"));
                    }
                    def!(*dst, Ty::Record(*child_record_id))
                }
                Inst::ListLen { dst, list } => {
                    if !matches!(ty_of(*list)?, Ty::List { .. }) {
                        return Err(format!("b{bi}: liste bekleniyordu"));
                    }
                    if !defined[list.0 as usize] {
                        return Err(format!("b{bi}: r{} tanımlanmadan kullanıldı", list.0));
                    }
                    def!(*dst, Ty::I64)
                }
                Inst::ListPush {
                    list_local,
                    item,
                    item_ty,
                }
                | Inst::ListRemoveVal {
                    list_local,
                    item,
                    item_ty,
                    ..
                } => {
                    if !matches!(local_ty(*list_local)?, Ty::List { .. }) {
                        return Err(format!("b{bi}: l{} liste değil", list_local.0));
                    }
                    use_reg(*item, *item_ty, &defined)?;
                }
                Inst::ListGet {
                    dst,
                    list,
                    elem_ty,
                    idx1,
                    ..
                } => {
                    if !matches!(ty_of(*list)?, Ty::List { .. }) || !defined[list.0 as usize] {
                        return Err(format!("b{bi}: liste yazmacı geçersiz"));
                    }
                    use_reg(*idx1, Ty::I64, &defined)?;
                    def!(*dst, *elem_ty)
                }
                Inst::ListSetAt {
                    list_local,
                    idx1,
                    item,
                    item_ty,
                    ..
                } => {
                    if !matches!(local_ty(*list_local)?, Ty::List { .. }) {
                        return Err(format!("b{bi}: l{} liste değil", list_local.0));
                    }
                    use_reg(*idx1, Ty::I64, &defined)?;
                    use_reg(*item, *item_ty, &defined)?;
                }
                Inst::ListRemoveAt {
                    list_local, idx1, ..
                } => {
                    if !matches!(local_ty(*list_local)?, Ty::List { .. }) {
                        return Err(format!("b{bi}: l{} liste değil", list_local.0));
                    }
                    use_reg(*idx1, Ty::I64, &defined)?;
                }
                Inst::ListContains {
                    dst,
                    list,
                    item,
                    item_ty,
                } => {
                    if !matches!(ty_of(*list)?, Ty::List { .. }) || !defined[list.0 as usize] {
                        return Err(format!("b{bi}: liste yazmacı geçersiz"));
                    }
                    use_reg(*item, *item_ty, &defined)?;
                    def!(*dst, Ty::Bool)
                }
                Inst::ListSort { list_local, .. } | Inst::ListClear { list_local } => {
                    if !matches!(local_ty(*list_local)?, Ty::List { .. }) {
                        return Err(format!("b{bi}: l{} liste değil", list_local.0));
                    }
                }
                Inst::DictNew {
                    dst,
                    key_kind,
                    val_kind,
                    key_print,
                    val_print,
                } => def!(
                    *dst,
                    Ty::Dict {
                        key_kind: *key_kind,
                        val_kind: *val_kind,
                        key_print: *key_print,
                        val_print: *val_print
                    }
                ),
                Inst::DictLen { dst, dict } => {
                    if !matches!(ty_of(*dict)?, Ty::Dict { .. }) || !defined[dict.0 as usize] {
                        return Err(format!("b{bi}: sözlük yazmacı geçersiz"));
                    }
                    def!(*dst, Ty::I64)
                }
                Inst::DictGet {
                    dst,
                    dict,
                    val_ty,
                    key,
                    key_ty,
                    ..
                } => {
                    if !matches!(ty_of(*dict)?, Ty::Dict { .. }) || !defined[dict.0 as usize] {
                        return Err(format!("b{bi}: sözlük yazmacı geçersiz"));
                    }
                    use_reg(*key, *key_ty, &defined)?;
                    def!(*dst, *val_ty)
                }
                Inst::DictSet {
                    dict_local,
                    key,
                    key_ty,
                    val,
                    val_ty,
                } => {
                    if !matches!(local_ty(*dict_local)?, Ty::Dict { .. }) {
                        return Err(format!("b{bi}: l{} sözlük değil", dict_local.0));
                    }
                    use_reg(*key, *key_ty, &defined)?;
                    use_reg(*val, *val_ty, &defined)?;
                }
                Inst::DictRemove {
                    dict_local,
                    key,
                    key_ty,
                    ..
                } => {
                    if !matches!(local_ty(*dict_local)?, Ty::Dict { .. }) {
                        return Err(format!("b{bi}: l{} sözlük değil", dict_local.0));
                    }
                    use_reg(*key, *key_ty, &defined)?;
                }
                Inst::DictContains {
                    dst,
                    dict,
                    key,
                    key_ty,
                } => {
                    if !matches!(ty_of(*dict)?, Ty::Dict { .. }) || !defined[dict.0 as usize] {
                        return Err(format!("b{bi}: sözlük yazmacı geçersiz"));
                    }
                    use_reg(*key, *key_ty, &defined)?;
                    def!(*dst, Ty::Bool)
                }
                Inst::DictKeyAt {
                    dst,
                    dict,
                    key_ty,
                    idx1,
                    ..
                } => {
                    if !matches!(ty_of(*dict)?, Ty::Dict { .. }) || !defined[dict.0 as usize] {
                        return Err(format!("b{bi}: sözlük yazmacı geçersiz"));
                    }
                    use_reg(*idx1, Ty::I64, &defined)?;
                    def!(*dst, *key_ty)
                }
                Inst::DictValAt {
                    dst,
                    dict,
                    val_ty,
                    idx1,
                    ..
                } => {
                    if !matches!(ty_of(*dict)?, Ty::Dict { .. }) || !defined[dict.0 as usize] {
                        return Err(format!("b{bi}: sözlük yazmacı geçersiz"));
                    }
                    use_reg(*idx1, Ty::I64, &defined)?;
                    def!(*dst, *val_ty)
                }
                Inst::Ask {
                    dst,
                    ty,
                    prompt,
                    var_name,
                    ..
                } => {
                    use_reg(*prompt, Ty::Str, &defined)?;
                    if var_name.0 as usize >= m.strings.len() {
                        return Err(format!("b{bi}: ${} diye metin yok", var_name.0));
                    }
                    def!(*dst, *ty)
                }
                Inst::Call {
                    dst,
                    func_idx,
                    args,
                } => {
                    let target = m
                        .funcs
                        .get(*func_idx as usize)
                        .ok_or_else(|| format!("b{bi}: f{func_idx} yok"))?;
                    if target.params.len() != args.len() {
                        return Err(format!("b{bi}: f{func_idx} argüman sayısı uyuşmuyor"));
                    }
                    for ((r, t), pt) in args.iter().zip(target.params.iter()) {
                        if t != pt {
                            return Err(format!("b{bi}: argüman türü {t} != {pt}"));
                        }
                        use_reg(*r, *t, &defined)?;
                    }
                    match (dst, target.ret) {
                        (Some(d), Some(rt)) => def!(*d, rt),
                        (None, None) => {}
                        _ => return Err(format!("b{bi}: dönüş değeri uyuşmuyor")),
                    }
                }
                Inst::CheckErr { dst } => def!(*dst, Ty::Bool),
                Inst::TakeErr { dst } => def!(*dst, Ty::Str),
                Inst::PrintErrAndExit | Inst::DepthInc { .. } | Inst::DepthDec => {}
                Inst::FileRead { dst, path, .. } => {
                    use_reg(*path, Ty::Str, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::FileWrite { content, path, .. } => {
                    use_reg(*content, Ty::Str, &defined)?;
                    use_reg(*path, Ty::Str, &defined)?;
                }
                Inst::PathDelete { path, .. } | Inst::DirCreate { path, .. } => {
                    use_reg(*path, Ty::Str, &defined)?;
                }
                Inst::FileCopy { src, dst_path, .. } => {
                    use_reg(*src, Ty::Str, &defined)?;
                    use_reg(*dst_path, Ty::Str, &defined)?;
                }
                Inst::FileRename {
                    old_path, new_path, ..
                } => {
                    use_reg(*old_path, Ty::Str, &defined)?;
                    use_reg(*new_path, Ty::Str, &defined)?;
                }
                Inst::DirList { dst, path, .. } => {
                    use_reg(*path, Ty::Str, &defined)?;
                    def!(
                        *dst,
                        Ty::List {
                            elem_kind: 3,
                            elem_print: 3,
                        }
                    );
                }
                Inst::TextLen { dst, text } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    def!(*dst, Ty::I64);
                }
                Inst::TextIndex {
                    dst, text, idx1, ..
                } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    use_reg(*idx1, Ty::I64, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::TextSlice {
                    dst,
                    text,
                    bas1,
                    bit1,
                    ..
                } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    use_reg(*bas1, Ty::I64, &defined)?;
                    use_reg(*bit1, Ty::I64, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::TextUpper { dst, text }
                | Inst::TextLower { dst, text }
                | Inst::TextTrim { dst, text } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::TextConcat { dst, a, b } => {
                    use_reg(*a, Ty::Str, &defined)?;
                    use_reg(*b, Ty::Str, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::TextContains { dst, text, needle } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    use_reg(*needle, Ty::Str, &defined)?;
                    def!(*dst, Ty::Bool);
                }
                Inst::TextStartsWith { dst, text, prefix } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    use_reg(*prefix, Ty::Str, &defined)?;
                    def!(*dst, Ty::Bool);
                }
                Inst::TextEndsWith { dst, text, suffix } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    use_reg(*suffix, Ty::Str, &defined)?;
                    def!(*dst, Ty::Bool);
                }
                Inst::TextReplace {
                    dst,
                    text,
                    old,
                    new,
                } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    use_reg(*old, Ty::Str, &defined)?;
                    use_reg(*new, Ty::Str, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::TextSplit { dst, text, sep } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    use_reg(*sep, Ty::Str, &defined)?;
                    def!(
                        *dst,
                        Ty::List {
                            elem_kind: 3,
                            elem_print: 3,
                        }
                    );
                }
                Inst::NowDate { dst } | Inst::NowTime { dst } | Inst::TimeZone { dst } => {
                    def!(*dst, Ty::Str);
                }
                Inst::MonotonicMs { dst } => {
                    def!(*dst, Ty::I64);
                }
                Inst::DateAddDays {
                    dst, date, days, ..
                } => {
                    use_reg(*date, Ty::Str, &defined)?;
                    use_reg(*days, Ty::I64, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::TimeAddHours {
                    dst, time, hours, ..
                } => {
                    use_reg(*time, Ty::Str, &defined)?;
                    use_reg(*hours, Ty::I64, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::DateDiffDays { dst, t1, t2, .. } => {
                    use_reg(*t1, Ty::Str, &defined)?;
                    use_reg(*t2, Ty::Str, &defined)?;
                    def!(*dst, Ty::I64);
                }
                Inst::JsonParse { dst, text, .. } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    def!(*dst, Ty::Json);
                }
                Inst::JsonEmptyObj { dst } | Inst::JsonEmptyArr { dst } => {
                    def!(*dst, Ty::Json);
                }
                Inst::JsonValid { dst, text } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    def!(*dst, Ty::Bool);
                }
                Inst::JsonStringify { dst, json } => {
                    use_reg(*json, Ty::Json, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::JsonField { dst, json, key, .. } => {
                    use_reg(*json, Ty::Json, &defined)?;
                    use_reg(*key, Ty::Str, &defined)?;
                    def!(*dst, Ty::Json);
                }
                Inst::JsonArrayAt {
                    dst, json, idx1, ..
                } => {
                    use_reg(*json, Ty::Json, &defined)?;
                    use_reg(*idx1, Ty::I64, &defined)?;
                    def!(*dst, Ty::Json);
                }
                Inst::JsonSetField {
                    json_local,
                    key,
                    val,
                    val_ty,
                    ..
                } => {
                    if local_ty(*json_local)? != Ty::Json {
                        return Err(format!("b{bi}: l{} json değil", json_local.0));
                    }
                    use_reg(*key, Ty::Str, &defined)?;
                    use_reg(*val, *val_ty, &defined)?;
                }
                Inst::JsonPush {
                    json_local,
                    val,
                    val_ty,
                    ..
                } => {
                    if local_ty(*json_local)? != Ty::Json {
                        return Err(format!("b{bi}: l{} json değil", json_local.0));
                    }
                    use_reg(*val, *val_ty, &defined)?;
                }
                Inst::JsonRemove {
                    json_local, key, ..
                } => {
                    if local_ty(*json_local)? != Ty::Json {
                        return Err(format!("b{bi}: l{} json değil", json_local.0));
                    }
                    use_reg(*key, Ty::Str, &defined)?;
                }
                Inst::JsonLen { dst, json } => {
                    use_reg(*json, Ty::Json, &defined)?;
                    def!(*dst, Ty::I64);
                }
                Inst::JsonContains { dst, json, key } => {
                    use_reg(*json, Ty::Json, &defined)?;
                    use_reg(*key, Ty::Str, &defined)?;
                    def!(*dst, Ty::Bool);
                }
                Inst::HttpRequest {
                    dst,
                    method,
                    url,
                    body,
                    ct,
                    ..
                } => {
                    use_reg(*method, Ty::Str, &defined)?;
                    use_reg(*url, Ty::Str, &defined)?;
                    if let Some(b) = body {
                        use_reg(*b, Ty::Str, &defined)?;
                    }
                    if let Some(c) = ct {
                        use_reg(*c, Ty::Str, &defined)?;
                    }
                    def!(*dst, Ty::HttpResp);
                }
                Inst::HttpRespStatus { dst, resp } => {
                    use_reg(*resp, Ty::HttpResp, &defined)?;
                    def!(*dst, Ty::I64);
                }
                Inst::HttpRespBody { dst, resp } => {
                    use_reg(*resp, Ty::HttpResp, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::HttpServerNew { dst } => {
                    def!(*dst, Ty::I64);
                }
                Inst::HttpRoute {
                    server,
                    method,
                    path,
                    handler_func_idx,
                } => {
                    use_reg(*server, Ty::I64, &defined)?;
                    use_reg(*method, Ty::Str, &defined)?;
                    use_reg(*path, Ty::Str, &defined)?;
                    if (*handler_func_idx as usize) >= m.funcs.len() {
                        return Err(format!("b{bi}: f{handler_func_idx} yok"));
                    }
                }
                Inst::HttpReqBody { dst, istek } | Inst::HttpReqPath { dst, istek } => {
                    use_reg(*istek, Ty::I64, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::HttpReply {
                    istek,
                    status,
                    body,
                    ct,
                } => {
                    use_reg(*istek, Ty::I64, &defined)?;
                    use_reg(*status, Ty::I64, &defined)?;
                    use_reg(*body, Ty::Str, &defined)?;
                    use_reg(*ct, Ty::Str, &defined)?;
                }
                Inst::HttpServeBg {
                    dst_port,
                    server,
                    port,
                    ..
                } => {
                    use_reg(*server, Ty::I64, &defined)?;
                    use_reg(*port, Ty::I64, &defined)?;
                    def!(*dst_port, Ty::I64);
                }
                Inst::HttpServeWait { server, port, .. } => {
                    use_reg(*server, Ty::I64, &defined)?;
                    use_reg(*port, Ty::I64, &defined)?;
                }
                Inst::HttpServerStop { server } => {
                    use_reg(*server, Ty::I64, &defined)?;
                }
                Inst::WsConnect { dst, url, .. } => {
                    use_reg(*url, Ty::Str, &defined)?;
                    def!(*dst, Ty::I64);
                }
                Inst::WsSend { conn, msg, .. } => {
                    use_reg(*conn, Ty::I64, &defined)?;
                    use_reg(*msg, Ty::Str, &defined)?;
                }
                Inst::WsRecv { dst, conn, .. } => {
                    use_reg(*conn, Ty::I64, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::WsClose { conn } => {
                    use_reg(*conn, Ty::I64, &defined)?;
                }
                Inst::DbConnect { dst, path, .. } => {
                    use_reg(*path, Ty::Str, &defined)?;
                    def!(*dst, Ty::I64);
                }
                Inst::DbExec {
                    db, sql, params, ..
                } => {
                    use_reg(*db, Ty::I64, &defined)?;
                    use_reg(*sql, Ty::Str, &defined)?;
                    if let Some(p) = params
                        && (!matches!(ty_of(*p)?, Ty::List { .. }) || !defined[p.0 as usize])
                    {
                        return Err(format!("b{bi}: geçersiz SQL parametre listesi"));
                    }
                }
                Inst::DbQuery {
                    dst,
                    db,
                    sql,
                    params,
                    ..
                } => {
                    use_reg(*db, Ty::I64, &defined)?;
                    use_reg(*sql, Ty::Str, &defined)?;
                    if let Some(p) = params
                        && (!matches!(ty_of(*p)?, Ty::List { .. }) || !defined[p.0 as usize])
                    {
                        return Err(format!("b{bi}: geçersiz SQL parametre listesi"));
                    }
                    def!(*dst, Ty::Json);
                }
                Inst::DbTx { db, .. } | Inst::DbClose { db } => {
                    use_reg(*db, Ty::I64, &defined)?;
                }
                Inst::GuiInit { name } => {
                    if let Some(n) = name {
                        use_reg(*n, Ty::Str, &defined)?;
                    }
                }
                Inst::GuiWindowProp {
                    title,
                    width,
                    height,
                } => {
                    if let Some(t) = title {
                        use_reg(*t, Ty::Str, &defined)?;
                    }
                    if let Some(w) = width {
                        use_reg(*w, Ty::I64, &defined)?;
                    }
                    if let Some(h) = height {
                        use_reg(*h, Ty::I64, &defined)?;
                    }
                }
                Inst::GuiAddLabel { text }
                | Inst::GuiAddButton { text }
                | Inst::GuiAddCheckbox { text } => {
                    use_reg(*text, Ty::Str, &defined)?;
                }
                Inst::GuiAddTextInput { name, hint } => {
                    use_reg(*name, Ty::Str, &defined)?;
                    if let Some(h) = hint {
                        use_reg(*h, Ty::Str, &defined)?;
                    }
                }
                Inst::GuiOnClick {
                    button,
                    handler_func_idx,
                } => {
                    use_reg(*button, Ty::Str, &defined)?;
                    if (*handler_func_idx as usize) >= m.funcs.len() {
                        return Err(format!("b{bi}: f{handler_func_idx} yok"));
                    }
                }
                Inst::GuiLifecycle {
                    handler_func_idx, ..
                } => {
                    if (*handler_func_idx as usize) >= m.funcs.len() {
                        return Err(format!("b{bi}: f{handler_func_idx} yok"));
                    }
                }
                Inst::GuiMessage { msg } => {
                    use_reg(*msg, Ty::Str, &defined)?;
                }
                Inst::GuiReadInput { dst, name } => {
                    use_reg(*name, Ty::Str, &defined)?;
                    def!(*dst, Ty::Str);
                }
                Inst::GuiRun => {}
                Inst::GameNew | Inst::GameStart | Inst::GameStop => {}
                Inst::GameWindowProp {
                    title,
                    width,
                    height,
                } => {
                    if let Some(t) = title {
                        use_reg(*t, Ty::Str, &defined)?;
                    }
                    if let Some(w) = width {
                        use_reg(*w, Ty::I64, &defined)?;
                    }
                    if let Some(h) = height {
                        use_reg(*h, Ty::I64, &defined)?;
                    }
                }
                Inst::GameEntity {
                    name,
                    x,
                    y,
                    w,
                    h,
                    color,
                } => {
                    use_reg(*name, Ty::Str, &defined)?;
                    use_reg(*x, Ty::F64, &defined)?;
                    use_reg(*y, Ty::F64, &defined)?;
                    use_reg(*w, Ty::F64, &defined)?;
                    use_reg(*h, Ty::F64, &defined)?;
                    use_reg(*color, Ty::Str, &defined)?;
                }
                Inst::GameLoop { handler_func_idx } => {
                    if (*handler_func_idx as usize) >= m.funcs.len() {
                        return Err(format!("b{bi}: f{handler_func_idx} yok"));
                    }
                }
                Inst::GameClear { color }
                | Inst::GameDrawEntity { name: color }
                | Inst::GamePlaySound { sound: color } => {
                    use_reg(*color, Ty::Str, &defined)?;
                }
                Inst::GameDrawText { text, x, y } => {
                    use_reg(*text, Ty::Str, &defined)?;
                    use_reg(*x, Ty::F64, &defined)?;
                    use_reg(*y, Ty::F64, &defined)?;
                }
                Inst::GameMoveEntity { name, dx, dy } => {
                    use_reg(*name, Ty::Str, &defined)?;
                    use_reg(*dx, Ty::F64, &defined)?;
                    use_reg(*dy, Ty::F64, &defined)?;
                }
                Inst::GameKeyDown { dst, key } => {
                    use_reg(*key, Ty::Str, &defined)?;
                    def!(*dst, Ty::Bool);
                }
                Inst::GameCollide { dst, a, b } => {
                    use_reg(*a, Ty::Str, &defined)?;
                    use_reg(*b, Ty::Str, &defined)?;
                    def!(*dst, Ty::Bool);
                }
                Inst::GameDeltaTime { dst } => {
                    def!(*dst, Ty::F64);
                }
            }
        }
        match &b.term {
            Term::Jump(t) if t.0 >= nb => return Err(format!("b{bi}: b{} yok", t.0)),
            Term::Branch { cond, then_, else_ } => {
                use_reg(*cond, Ty::Bool, &defined)?;
                if then_.0 >= nb || else_.0 >= nb {
                    return Err(format!("b{bi}: dal hedefi yok"));
                }
            }
            Term::ReturnVal(Some(r)) => {
                let rt = f.ret.ok_or_else(|| format!("b{bi}: dönüş türü yok"))?;
                use_reg(*r, rt, &defined)?;
            }
            _ => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Block, Func, Inst, Module, Reg, Term, Ty};

    #[test]
    fn enum_tag_ve_alan_dogrulama() {
        let gecerli = Module {
            strings: vec![],
            funcs: vec![],
            main: Func {
                name: "ana".into(),
                params: vec![],
                ret: None,
                locals: vec![],
                regs: vec![Ty::Enum(0), Ty::I64, Ty::Enum(0), Ty::I64, Ty::I64],
                blocks: vec![Block {
                    insts: vec![
                        Inst::EnumNew {
                            dst: Reg(0),
                            enum_id: 0,
                            tag: 1,
                            elem_kinds: vec![0],
                        },
                        Inst::ConstI { dst: Reg(1), v: 42 },
                        Inst::EnumSetReg {
                            dst: Reg(2),
                            enum_val: Reg(0),
                            field_idx: 0,
                            item: Reg(1),
                            item_ty: Ty::I64,
                        },
                        Inst::EnumTag {
                            dst: Reg(3),
                            enum_val: Reg(2),
                        },
                        Inst::EnumField {
                            dst: Reg(4),
                            enum_val: Reg(2),
                            field_idx: 0,
                            field_ty: Ty::I64,
                        },
                    ],
                    term: Term::Return,
                }],
            },
        };
        assert!(verify(&gecerli).is_ok());

        // Geçersiz: EnumTag hedefi Enum olmayan bir yazmaçta çağrılamaz
        let gecersiz = Module {
            strings: vec![],
            funcs: vec![],
            main: Func {
                name: "ana".into(),
                params: vec![],
                ret: None,
                locals: vec![],
                regs: vec![Ty::I64, Ty::I64],
                blocks: vec![Block {
                    insts: vec![
                        Inst::ConstI { dst: Reg(0), v: 7 },
                        Inst::EnumTag {
                            dst: Reg(1),
                            enum_val: Reg(0),
                        },
                    ],
                    term: Term::Return,
                }],
            },
        };
        assert!(verify(&gecersiz).is_err());
    }

    #[test]
    fn esle_karar_agaci_ve_hata_denetimi() {
        let src = r#"
durum Renk:
    Kırmızı
    Rgb(r: tam sayı, g: tam sayı, b: tam sayı)
tamamdır.
r1 Renk::Rgb(10, 20, 30) olsun.
r1 eşle:
    Renk::Kırmızı =>
        0 de.
    Renk::Rgb(k, y, m) =>
        k + y + m de.
tamamdır.
"#;
        let sm = kadir_diagnostics::SourceMap::new("<test>", src.to_string());
        let parsed = kadir_syntax::parse(&sm.text);
        assert!(parsed.diagnostics.is_empty(), "{:?}", parsed.diagnostics);
        let checked = kadir_sema::check(&parsed.program, &sm);
        assert!(!checked.has_errors(), "{:?}", checked.diagnostics);
        let ir = crate::lower::lower(&checked.program, &sm);
        assert!(verify(&ir).is_ok());

        // EnumTag ve EnumField yönergelerinin üretildiğini doğrula
        let has_tag = ir.main.blocks.iter().any(|b| {
            b.insts
                .iter()
                .any(|inst| matches!(inst, Inst::EnumTag { .. }))
        });
        let has_field = ir.main.blocks.iter().any(|b| {
            b.insts
                .iter()
                .any(|inst| matches!(inst, Inst::EnumField { .. }))
        });
        assert!(has_tag && has_field);

        // Geçersiz: EnumField hedefi Enum olmayan bir yazmaçta reddedilir
        let gecersiz_field = Module {
            strings: vec![],
            funcs: vec![],
            main: Func {
                name: "ana".into(),
                params: vec![],
                ret: None,
                locals: vec![],
                regs: vec![Ty::I64, Ty::I64],
                blocks: vec![Block {
                    insts: vec![
                        Inst::ConstI { dst: Reg(0), v: 5 },
                        Inst::EnumField {
                            dst: Reg(1),
                            enum_val: Reg(0),
                            field_idx: 0,
                            field_ty: Ty::I64,
                        },
                    ],
                    term: Term::Return,
                }],
            },
        };
        assert!(verify(&gecersiz_field).is_err());
    }
}
