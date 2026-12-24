//! TAST → IR indirgemesi (RC+COW sahiplik kurallarıyla).

use crate::*;
use kadir_diagnostics::SourceMap;
use kadir_sema::{
    TBin, TExpr, TExprKind, TMatchArm, TPattern, TPatternKind, TProgram, TStmt, TStmtKind,
    TTemplatePart, Ty as STy, VarId,
};
use kadir_syntax::ast::CmpOp;
use std::collections::HashMap;

fn elem_info(t: &STy) -> (u8, u8) {
    match t {
        STy::Tam => (0, 0),
        STy::Ondalik => (1, 1),
        STy::Mantik => (2, 2),
        STy::Metin => (3, 3),
        STy::Liste(_) => (3, 4),
        STy::Sozluk(_, _) => (3, 5),
        STy::Json => (3, 6),
        STy::HttpResp => (3, 7),
        STy::WsConn => (0, 0),
        STy::DbConn => (0, 0),
        STy::Kayit(_) | STy::Enum(_) | STy::Is { .. } => (3, 8),
        STy::Bilinmeyen | STy::Hata => unreachable!("belirsiz/hatalı tür IR'a indirgenmez"),
    }
}

fn ir_ty(t: &STy) -> Ty {
    match t {
        STy::Tam => Ty::I64,
        STy::Ondalik => Ty::F64,
        STy::Metin => Ty::Str,
        STy::Mantik => Ty::Bool,
        STy::Liste(ic) => {
            let (elem_kind, elem_print) = elem_info(ic);
            Ty::List {
                elem_kind,
                elem_print,
            }
        }
        STy::Sozluk(k, v) => {
            let (key_kind, key_print) = elem_info(k);
            let (val_kind, val_print) = elem_info(v);
            Ty::Dict {
                key_kind,
                val_kind,
                key_print,
                val_print,
            }
        }
        STy::Json => Ty::Json,
        STy::HttpResp => Ty::HttpResp,
        STy::WsConn => Ty::I64,
        STy::DbConn => Ty::I64,
        STy::Kayit(id) => Ty::Record(*id),
        STy::Enum(id) => Ty::Enum(*id),
        STy::Is { .. } => Ty::Func,
        STy::Bilinmeyen | STy::Hata => unreachable!("hatalı program IR'a indirgenmez"),
    }
}

struct LoopTarget {
    cont_b: BlockId,
    break_b: BlockId,
    scope_depth: usize,
}

struct Lower<'a> {
    sm: &'a SourceMap,
    strings: &'a mut Vec<String>,
    str_ids: &'a mut HashMap<String, StrId>,
    func_rets: &'a [Option<Ty>],
    locals: Vec<Ty>,
    regs: Vec<Ty>,
    blocks: Vec<Block>,
    cur: usize,
    loops: Vec<LoopTarget>,
    heap_scopes: Vec<Vec<Local>>,
    assigned: Vec<bool>,
    /// `(hata_hedef_bloğu, temizlenecek_kapsam_derinliği)`
    err_targets: Vec<(BlockId, usize)>,
    http_server_local: Option<Local>,
    env_local: Option<Local>,
}

pub fn lower(p: &TProgram, sm: &SourceMap) -> Module {
    let mut strings = Vec::new();
    let mut str_ids = HashMap::new();
    let func_rets: Vec<Option<Ty>> = p.funcs.iter().map(|f| f.ret.as_ref().map(ir_ty)).collect();

    let mut funcs = Vec::with_capacity(p.funcs.len());
    for f in &p.funcs {
        let mut locals: Vec<Ty> = f.vars.iter().map(|v| ir_ty(&v.ty)).collect();
        let closure_env: Vec<Ty> = f.closure_env.iter().map(ir_ty).collect();
        let mut params = Vec::with_capacity(f.param_count + usize::from(f.is_closure));
        if f.is_closure {
            params.push(Ty::EnvPtr);
        }
        params.extend_from_slice(&locals[..f.param_count]);
        let env_local = if f.is_closure {
            let loc = Local(locals.len() as u32);
            locals.push(Ty::EnvPtr);
            Some(loc)
        } else {
            None
        };
        let ret = f.ret.as_ref().map(ir_ty);
        let mut assigned = vec![false; locals.len()];
        let mut init_heap = Vec::new();
        for (i, t) in locals[..f.param_count].iter().enumerate() {
            assigned[i] = true;
            if t.is_heap() {
                init_heap.push(Local(i as u32));
            }
        }
        if let Some(el) = env_local {
            assigned[el.0 as usize] = true;
        }
        let mut l = Lower {
            sm,
            strings: &mut strings,
            str_ids: &mut str_ids,
            func_rets: &func_rets,
            locals,
            regs: Vec::new(),
            blocks: vec![
                Block {
                    insts: Vec::new(),
                    term: Term::ReturnErr,
                },
                Block {
                    insts: Vec::new(),
                    term: Term::ReturnErr,
                },
            ],
            cur: 0,
            loops: Vec::new(),
            heap_scopes: vec![init_heap],
            assigned,
            err_targets: vec![(BlockId(1), 0)],
            http_server_local: None,
            env_local,
        };
        if let Some(el) = env_local {
            let er = l.reg(Ty::EnvPtr);
            l.emit(Inst::ParamGet { dst: er, idx: 0 });
            l.emit(Inst::Store { local: el, src: er });
        }
        l.emit(Inst::DepthInc { line: 0 });
        l.emit_check_err();
        l.stmts(&f.body);
        l.release_top_scope();
        l.emit(Inst::DepthDec);
        if ret.is_none() {
            l.set_term(Term::ReturnVal(None));
        }
        // b1: iş hata çıkış bloğu (kapsamlar temizlenmiş gelir, derinlik azalt ve dön)
        let saved_cur = l.cur;
        l.cur = 1;
        l.emit(Inst::DepthDec);
        l.set_term(Term::ReturnErr);
        l.cur = saved_cur;

        funcs.push(Func {
            name: f.symbol_name.clone(),
            params,
            ret,
            closure_env,
            locals: l.locals,
            regs: l.regs,
            blocks: l.blocks,
        });
    }

    let locals: Vec<Ty> = p.vars.iter().map(|v| ir_ty(&v.ty)).collect();
    let assigned = vec![false; locals.len()];
    let mut l = Lower {
        sm,
        strings: &mut strings,
        str_ids: &mut str_ids,
        func_rets: &func_rets,
        locals,
        regs: Vec::new(),
        blocks: vec![
            Block {
                insts: Vec::new(),
                term: Term::Return,
            },
            Block {
                insts: Vec::new(),
                term: Term::Return,
            },
        ],
        cur: 0,
        loops: Vec::new(),
        heap_scopes: vec![Vec::new()],
        assigned,
        err_targets: vec![(BlockId(1), 0)],
        http_server_local: None,
        env_local: None,
    };
    l.stmts(&p.stmts);
    l.release_top_scope();
    l.set_term(Term::Return);
    // b1: ana program yakalanmamış hata çıkışı
    l.cur = 1;
    l.emit(Inst::PrintErrAndExit);
    l.set_term(Term::Return);
    let main_func = Func {
        name: "kadir_ana".into(),
        params: Vec::new(),
        ret: None,
        closure_env: Vec::new(),
        locals: l.locals,
        regs: l.regs,
        blocks: l.blocks,
    };
    Module {
        strings,
        funcs,
        main: main_func,
    }
}

impl<'a> Lower<'a> {
    fn reg(&mut self, t: Ty) -> Reg {
        self.regs.push(t);
        Reg(self.regs.len() as u32 - 1)
    }
    fn local(&mut self, t: Ty) -> Local {
        self.locals.push(t);
        self.assigned.push(false);
        Local(self.locals.len() as u32 - 1)
    }
    fn emit(&mut self, i: Inst) {
        self.blocks[self.cur].insts.push(i);
    }
    fn new_block(&mut self) -> usize {
        self.blocks.push(Block {
            insts: Vec::new(),
            term: Term::Return,
        });
        self.blocks.len() - 1
    }
    fn set_term(&mut self, t: Term) {
        self.blocks[self.cur].term = t;
    }
    fn line_of(&self, span: kadir_diagnostics::Span) -> u32 {
        self.sm.line_col(span.start).0 as u32
    }
    fn intern(&mut self, s: &str) -> StrId {
        if let Some(id) = self.str_ids.get(s) {
            return *id;
        }
        let id = StrId(self.strings.len() as u32);
        self.strings.push(s.to_string());
        self.str_ids.insert(s.to_string(), id);
        id
    }

    fn store_local(&mut self, loc: Local, src: Reg) {
        if self.locals[loc.0 as usize].is_heap() && self.assigned[loc.0 as usize] {
            self.emit(Inst::ReleaseLocal { local: loc });
        }
        self.emit(Inst::Store { local: loc, src });
        self.assigned[loc.0 as usize] = true;
    }

    fn release_if_heap(&mut self, r: Reg, ty: Ty) {
        if ty.is_heap() {
            self.emit(Inst::ReleaseVal { ptr: r });
        }
    }

    fn push_scope(&mut self) {
        self.heap_scopes.push(Vec::new());
    }

    fn release_top_scope(&mut self) {
        if let Some(top) = self.heap_scopes.pop() {
            for loc in top.into_iter().rev() {
                self.emit(Inst::ReleaseLocal { local: loc });
            }
        }
    }

    fn release_scopes_down_to(&mut self, target_depth: usize) {
        for depth in (target_depth..self.heap_scopes.len()).rev() {
            let locs = self.heap_scopes[depth].clone();
            for loc in locs.into_iter().rev() {
                self.emit(Inst::ReleaseLocal { local: loc });
            }
        }
    }

    fn emit_check_err(&mut self) {
        let chk = self.reg(Ty::Bool);
        self.emit(Inst::CheckErr { dst: chk });
        let cleanup_b = self.new_block();
        let ok_b = self.new_block();
        self.set_term(Term::Branch {
            cond: chk,
            then_: BlockId(cleanup_b as u32),
            else_: BlockId(ok_b as u32),
        });
        self.cur = cleanup_b;
        let (target_b, depth) = *self.err_targets.last().unwrap();
        self.release_scopes_down_to(depth);
        self.set_term(Term::Jump(target_b));
        self.cur = ok_b;
    }

    fn lower_match(&mut self, scrutinee: &TExpr, arms: &[TMatchArm]) {
        let scrut_reg = self.expr(scrutinee);
        let scrut_ty = ir_ty(&scrutinee.ty);
        self.push_scope();
        let scrut_loc = self.local(scrut_ty);
        self.store_local(scrut_loc, scrut_reg);
        if scrut_ty.is_heap() {
            self.heap_scopes.last_mut().unwrap().push(scrut_loc);
        }

        let join_b = self.new_block();
        for arm in arms {
            let next_arm_b = self.new_block();
            let arm_match_b = self.new_block();

            let s_val = self.reg(scrut_ty);
            self.emit(Inst::Load {
                dst: s_val,
                local: scrut_loc,
            });
            let mut bindings = Vec::new();
            self.lower_pattern_test(&arm.pattern, s_val, next_arm_b, &mut bindings);
            self.set_term(Term::Jump(BlockId(arm_match_b as u32)));

            self.cur = arm_match_b;
            self.push_scope();
            for (var_id, val_reg, v_ty) in bindings {
                if v_ty.is_heap() {
                    self.emit(Inst::Retain { ptr: val_reg });
                }
                let loc = Local(var_id.0);
                self.store_local(loc, val_reg);
                if v_ty.is_heap() {
                    self.heap_scopes.last_mut().unwrap().push(loc);
                }
            }
            self.stmts(&arm.body);
            self.release_top_scope();
            self.set_term(Term::Jump(BlockId(join_b as u32)));

            self.cur = next_arm_b;
        }
        self.set_term(Term::Jump(BlockId(join_b as u32)));
        self.cur = join_b;
        self.release_top_scope();
    }

    fn lower_pattern_test(
        &mut self,
        pat: &TPattern,
        val_reg: Reg,
        fail_b: usize,
        bindings: &mut Vec<(VarId, Reg, Ty)>,
    ) {
        match &pat.kind {
            TPatternKind::Wildcard => {}
            TPatternKind::Bind { var, ty } => {
                bindings.push((*var, val_reg, ir_ty(ty)));
            }
            TPatternKind::EnumVariant { tag, fields, .. } => {
                let tag_reg = self.reg(Ty::I64);
                self.emit(Inst::EnumTag {
                    dst: tag_reg,
                    enum_val: val_reg,
                });
                let want_tag = self.reg(Ty::I64);
                self.emit(Inst::ConstI {
                    dst: want_tag,
                    v: *tag as i64,
                });
                let cond = self.reg(Ty::Bool);
                self.emit(Inst::Cmp {
                    dst: cond,
                    op: CmpKind::Eq,
                    ty: Ty::I64,
                    a: tag_reg,
                    b: want_tag,
                });
                let ok_b = self.new_block();
                self.set_term(Term::Branch {
                    cond,
                    then_: BlockId(ok_b as u32),
                    else_: BlockId(fail_b as u32),
                });
                self.cur = ok_b;
                for (fidx, fty, sub_pat) in fields {
                    if matches!(sub_pat.kind, TPatternKind::Wildcard) {
                        continue;
                    }
                    let f_ir_ty = ir_ty(fty);
                    let f_reg = self.reg(f_ir_ty);
                    self.emit(Inst::EnumField {
                        dst: f_reg,
                        enum_val: val_reg,
                        field_idx: *fidx,
                        field_ty: f_ir_ty,
                    });
                    self.lower_pattern_test(sub_pat, f_reg, fail_b, bindings);
                }
            }
        }
    }

    fn scoped_stmts(&mut self, ss: &[TStmt]) {
        self.push_scope();
        self.stmts(ss);
        self.release_top_scope();
    }

    fn stmts(&mut self, ss: &[TStmt]) {
        for s in ss {
            self.stmt(s);
        }
    }

    fn stmt(&mut self, s: &TStmt) {
        let line = self.line_of(s.span);
        match &s.kind {
            TStmtKind::Define(v, e) => {
                let loc = Local(v.0);
                let r = match e.kind {
                    TExprKind::EmptyList => {
                        let Ty::List {
                            elem_kind,
                            elem_print,
                        } = self.locals[loc.0 as usize]
                        else {
                            unreachable!()
                        };
                        let d = self.reg(self.locals[loc.0 as usize]);
                        self.emit(Inst::ListNew {
                            dst: d,
                            elem_kind,
                            elem_print,
                        });
                        d
                    }
                    TExprKind::EmptyDict => {
                        let Ty::Dict {
                            key_kind,
                            val_kind,
                            key_print,
                            val_print,
                        } = self.locals[loc.0 as usize]
                        else {
                            unreachable!()
                        };
                        let d = self.reg(self.locals[loc.0 as usize]);
                        self.emit(Inst::DictNew {
                            dst: d,
                            key_kind,
                            val_kind,
                            key_print,
                            val_print,
                        });
                        d
                    }
                    _ => self.expr(e),
                };
                if self.locals[loc.0 as usize].is_heap() {
                    self.heap_scopes.last_mut().unwrap().push(loc);
                }
                self.store_local(loc, r);
            }
            TStmtKind::Update(v, e) => {
                let loc = Local(v.0);
                let r = match e.kind {
                    TExprKind::EmptyList => {
                        let Ty::List {
                            elem_kind,
                            elem_print,
                        } = self.locals[loc.0 as usize]
                        else {
                            unreachable!()
                        };
                        let d = self.reg(self.locals[loc.0 as usize]);
                        self.emit(Inst::ListNew {
                            dst: d,
                            elem_kind,
                            elem_print,
                        });
                        d
                    }
                    TExprKind::EmptyDict => {
                        let Ty::Dict {
                            key_kind,
                            val_kind,
                            key_print,
                            val_print,
                        } = self.locals[loc.0 as usize]
                        else {
                            unreachable!()
                        };
                        let d = self.reg(self.locals[loc.0 as usize]);
                        self.emit(Inst::DictNew {
                            dst: d,
                            key_kind,
                            val_kind,
                            key_print,
                            val_print,
                        });
                        d
                    }
                    _ => self.expr(e),
                };
                self.store_local(loc, r);
            }
            TStmtKind::Say(e) => {
                let ty = ir_ty(&e.ty);
                let r = self.expr(e);
                self.emit(Inst::Print { ty, src: r });
                self.release_if_heap(r, ty);
            }
            TStmtKind::SayTemplate(parts) => {
                for p in parts {
                    match p {
                        TTemplatePart::Lit(lit) => {
                            let id = self.intern(lit);
                            let r = self.reg(Ty::Str);
                            self.emit(Inst::ConstStr { dst: r, id });
                            self.emit(Inst::PrintPart {
                                ty: Ty::Str,
                                src: r,
                            });
                        }
                        TTemplatePart::Var(VarId(i), st) => {
                            let ty = ir_ty(st);
                            let r = self.reg(ty);
                            self.emit(Inst::Load {
                                dst: r,
                                local: Local(*i),
                            });
                            self.emit(Inst::PrintPart { ty, src: r });
                        }
                        TTemplatePart::Capture(idx, st) => {
                            let ty = ir_ty(st);
                            let env_loc = self.env_local.expect("kapama ortamı yok");
                            let env_r = self.reg(Ty::EnvPtr);
                            self.emit(Inst::Load {
                                dst: env_r,
                                local: env_loc,
                            });
                            let r = self.reg(ty);
                            self.emit(Inst::ClosureEnvGet {
                                dst: r,
                                env: env_r,
                                index: *idx,
                                ty,
                            });
                            self.emit(Inst::PrintPart { ty, src: r });
                        }
                    }
                }
                self.emit(Inst::PrintNewline);
            }
            TStmtKind::If { arms, otherwise } => {
                let join = self.new_block();
                for (cond, body) in arms {
                    let c = self.expr(cond);
                    let then_b = self.new_block();
                    let next_b = self.new_block();
                    self.set_term(Term::Branch {
                        cond: c,
                        then_: BlockId(then_b as u32),
                        else_: BlockId(next_b as u32),
                    });
                    self.cur = then_b;
                    self.scoped_stmts(body);
                    self.set_term(Term::Jump(BlockId(join as u32)));
                    self.cur = next_b;
                }
                if let Some(body) = otherwise {
                    self.scoped_stmts(body);
                }
                self.set_term(Term::Jump(BlockId(join as u32)));
                self.cur = join;
            }
            TStmtKind::Match { scrutinee, arms } => {
                self.lower_match(scrutinee, arms);
            }
            TStmtKind::RepeatCount { count, body } => {
                let n_reg = self.expr(count);
                let cline = self.line_of(count.span);
                self.emit(Inst::CheckNonNeg {
                    a: n_reg,
                    line: cline,
                });
                self.emit_check_err();
                let limit_loc = self.local(Ty::I64);
                self.store_local(limit_loc, n_reg);
                let idx_loc = self.local(Ty::I64);
                let zero = self.reg(Ty::I64);
                self.emit(Inst::ConstI { dst: zero, v: 0 });
                self.store_local(idx_loc, zero);

                let cond_b = self.new_block();
                let body_b = self.new_block();
                let step_b = self.new_block();
                let exit_b = self.new_block();

                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = cond_b;
                let cur_i = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cur_i,
                    local: idx_loc,
                });
                let cur_n = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cur_n,
                    local: limit_loc,
                });
                let cmp = self.reg(Ty::Bool);
                self.emit(Inst::Cmp {
                    dst: cmp,
                    op: CmpKind::Lt,
                    ty: Ty::I64,
                    a: cur_i,
                    b: cur_n,
                });
                self.set_term(Term::Branch {
                    cond: cmp,
                    then_: BlockId(body_b as u32),
                    else_: BlockId(exit_b as u32),
                });

                self.cur = body_b;
                let scope_depth = self.heap_scopes.len();
                self.loops.push(LoopTarget {
                    cont_b: BlockId(step_b as u32),
                    break_b: BlockId(exit_b as u32),
                    scope_depth,
                });
                self.scoped_stmts(body);
                self.loops.pop();
                self.set_term(Term::Jump(BlockId(step_b as u32)));

                self.cur = step_b;
                let si = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: si,
                    local: idx_loc,
                });
                let one = self.reg(Ty::I64);
                self.emit(Inst::ConstI { dst: one, v: 1 });
                let next_i = self.reg(Ty::I64);
                self.emit(Inst::Bin {
                    dst: next_i,
                    op: BinKind::IAdd,
                    a: si,
                    b: one,
                    line: cline,
                });
                self.store_local(idx_loc, next_i);
                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = exit_b;
            }
            TStmtKind::RepeatWhile { cond, body } => {
                let cond_b = self.new_block();
                let body_b = self.new_block();
                let exit_b = self.new_block();

                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = cond_b;
                let c = self.expr(cond);
                self.set_term(Term::Branch {
                    cond: c,
                    then_: BlockId(body_b as u32),
                    else_: BlockId(exit_b as u32),
                });

                self.cur = body_b;
                let scope_depth = self.heap_scopes.len();
                self.loops.push(LoopTarget {
                    cont_b: BlockId(cond_b as u32),
                    break_b: BlockId(exit_b as u32),
                    scope_depth,
                });
                self.scoped_stmts(body);
                self.loops.pop();
                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = exit_b;
            }
            TStmtKind::Break => {
                let target = self.loops.last().unwrap();
                let exit_b = target.break_b;
                let depth = target.scope_depth;
                self.release_scopes_down_to(depth);
                self.set_term(Term::Jump(exit_b));
                let dead = self.new_block();
                self.cur = dead;
            }
            TStmtKind::Continue => {
                let target = self.loops.last().unwrap();
                let cont_b = target.cont_b;
                let depth = target.scope_depth;
                self.release_scopes_down_to(depth);
                self.set_term(Term::Jump(cont_b));
                let dead = self.new_block();
                self.cur = dead;
            }
            TStmtKind::ListPush { target, item } => {
                let it_ty = ir_ty(&item.ty);
                let r = self.expr(item);
                self.emit(Inst::ListPush {
                    list_local: Local(target.0),
                    item: r,
                    item_ty: it_ty,
                });
                self.release_if_heap(r, it_ty);
            }
            TStmtKind::ListRemoveVal { target, item } => {
                let it_ty = ir_ty(&item.ty);
                let r = self.expr(item);
                self.emit(Inst::ListRemoveVal {
                    list_local: Local(target.0),
                    item: r,
                    item_ty: it_ty,
                    line,
                });
                self.release_if_heap(r, it_ty);
                self.emit_check_err();
            }
            TStmtKind::ListRemoveAt { target, index } => {
                let idx = self.expr(index);
                self.emit(Inst::ListRemoveAt {
                    list_local: Local(target.0),
                    idx1: idx,
                    line,
                });
                self.emit_check_err();
            }
            TStmtKind::ListSetAt {
                target,
                index,
                value,
            } => {
                let idx = self.expr(index);
                let v_ty = ir_ty(&value.ty);
                let val = self.expr(value);
                self.emit(Inst::ListSetAt {
                    list_local: Local(target.0),
                    idx1: idx,
                    item: val,
                    item_ty: v_ty,
                    line,
                });
                self.release_if_heap(val, v_ty);
                self.emit_check_err();
            }
            TStmtKind::ListSort { target, descending } => {
                let list_ty = self.locals[target.0 as usize];
                let Ty::List { elem_print, .. } = list_ty else {
                    unreachable!()
                };
                self.emit(Inst::ListSort {
                    list_local: Local(target.0),
                    elem_sort: elem_print,
                    descending: *descending,
                });
            }
            TStmtKind::ListClear { target } => {
                self.emit(Inst::ListClear {
                    list_local: Local(target.0),
                });
            }
            TStmtKind::ForEach {
                container,
                var,
                body,
            } => {
                let list_ty = self.locals[container.0 as usize];
                let snap_loc = self.local(list_ty);
                let orig = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: orig,
                    local: Local(container.0),
                });
                self.emit(Inst::Retain { ptr: orig });
                self.store_local(snap_loc, orig);

                let len_r = self.reg(Ty::I64);
                let snap_r = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: snap_r,
                    local: snap_loc,
                });
                self.emit(Inst::ListLen {
                    dst: len_r,
                    list: snap_r,
                });
                let len_loc = self.local(Ty::I64);
                self.store_local(len_loc, len_r);

                let idx_loc = self.local(Ty::I64);
                let one_init = self.reg(Ty::I64);
                self.emit(Inst::ConstI {
                    dst: one_init,
                    v: 1,
                });
                self.store_local(idx_loc, one_init);

                let cond_b = self.new_block();
                let body_b = self.new_block();
                let step_b = self.new_block();
                let exit_b = self.new_block();

                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = cond_b;
                let ci = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: ci,
                    local: idx_loc,
                });
                let cl = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cl,
                    local: len_loc,
                });
                let cmp = self.reg(Ty::Bool);
                self.emit(Inst::Cmp {
                    dst: cmp,
                    op: CmpKind::Le,
                    ty: Ty::I64,
                    a: ci,
                    b: cl,
                });
                self.set_term(Term::Branch {
                    cond: cmp,
                    then_: BlockId(body_b as u32),
                    else_: BlockId(exit_b as u32),
                });

                self.cur = body_b;
                let var_loc = Local(var.0);
                let elem_ty = self.locals[var_loc.0 as usize];
                let sl = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: sl,
                    local: snap_loc,
                });
                let si = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: si,
                    local: idx_loc,
                });
                let elem_r = self.reg(elem_ty);
                self.emit(Inst::ListGet {
                    dst: elem_r,
                    list: sl,
                    elem_ty,
                    idx1: si,
                    line,
                });
                self.push_scope();
                if elem_ty.is_heap() {
                    self.heap_scopes.last_mut().unwrap().push(var_loc);
                }
                self.store_local(var_loc, elem_r);

                let scope_depth = self.heap_scopes.len() - 1;
                self.loops.push(LoopTarget {
                    cont_b: BlockId(step_b as u32),
                    break_b: BlockId(exit_b as u32),
                    scope_depth,
                });
                self.stmts(body);
                self.loops.pop();
                self.release_top_scope();
                self.set_term(Term::Jump(BlockId(step_b as u32)));

                self.cur = step_b;
                let xi = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: xi,
                    local: idx_loc,
                });
                let one = self.reg(Ty::I64);
                self.emit(Inst::ConstI { dst: one, v: 1 });
                let ni = self.reg(Ty::I64);
                self.emit(Inst::Bin {
                    dst: ni,
                    op: BinKind::IAdd,
                    a: xi,
                    b: one,
                    line,
                });
                self.store_local(idx_loc, ni);
                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = exit_b;
                self.emit(Inst::ReleaseLocal { local: snap_loc });
            }
            TStmtKind::DictSet { target, key, value } => {
                let kt = ir_ty(&key.ty);
                let vt = ir_ty(&value.ty);
                let kr = self.expr(key);
                let vr = self.expr(value);
                self.emit(Inst::DictSet {
                    dict_local: Local(target.0),
                    key: kr,
                    key_ty: kt,
                    val: vr,
                    val_ty: vt,
                });
                self.release_if_heap(kr, kt);
                self.release_if_heap(vr, vt);
            }
            TStmtKind::DictRemove { target, key } => {
                let kt = ir_ty(&key.ty);
                let kr = self.expr(key);
                self.emit(Inst::DictRemove {
                    dict_local: Local(target.0),
                    key: kr,
                    key_ty: kt,
                    line,
                });
                self.release_if_heap(kr, kt);
                self.emit_check_err();
            }
            TStmtKind::DictForEach {
                container,
                key_var,
                val_var,
                body,
            } => {
                let dict_ty = self.locals[container.0 as usize];
                let snap_loc = self.local(dict_ty);
                let orig = self.reg(dict_ty);
                self.emit(Inst::Load {
                    dst: orig,
                    local: Local(container.0),
                });
                self.emit(Inst::Retain { ptr: orig });
                self.store_local(snap_loc, orig);

                let len_r = self.reg(Ty::I64);
                let snap_r = self.reg(dict_ty);
                self.emit(Inst::Load {
                    dst: snap_r,
                    local: snap_loc,
                });
                self.emit(Inst::DictLen {
                    dst: len_r,
                    dict: snap_r,
                });
                let len_loc = self.local(Ty::I64);
                self.store_local(len_loc, len_r);

                let idx_loc = self.local(Ty::I64);
                let one_init = self.reg(Ty::I64);
                self.emit(Inst::ConstI {
                    dst: one_init,
                    v: 1,
                });
                self.store_local(idx_loc, one_init);

                let cond_b = self.new_block();
                let body_b = self.new_block();
                let step_b = self.new_block();
                let exit_b = self.new_block();

                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = cond_b;
                let ci = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: ci,
                    local: idx_loc,
                });
                let cl = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cl,
                    local: len_loc,
                });
                let cmp = self.reg(Ty::Bool);
                self.emit(Inst::Cmp {
                    dst: cmp,
                    op: CmpKind::Le,
                    ty: Ty::I64,
                    a: ci,
                    b: cl,
                });
                self.set_term(Term::Branch {
                    cond: cmp,
                    then_: BlockId(body_b as u32),
                    else_: BlockId(exit_b as u32),
                });

                self.cur = body_b;
                let k_loc = Local(key_var.0);
                let v_loc = Local(val_var.0);
                let k_ty = self.locals[k_loc.0 as usize];
                let v_ty = self.locals[v_loc.0 as usize];

                let sd1 = self.reg(dict_ty);
                self.emit(Inst::Load {
                    dst: sd1,
                    local: snap_loc,
                });
                let si1 = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: si1,
                    local: idx_loc,
                });
                let kr = self.reg(k_ty);
                self.emit(Inst::DictKeyAt {
                    dst: kr,
                    dict: sd1,
                    key_ty: k_ty,
                    idx1: si1,
                    line,
                });

                let sd2 = self.reg(dict_ty);
                self.emit(Inst::Load {
                    dst: sd2,
                    local: snap_loc,
                });
                let si2 = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: si2,
                    local: idx_loc,
                });
                let vr = self.reg(v_ty);
                self.emit(Inst::DictValAt {
                    dst: vr,
                    dict: sd2,
                    val_ty: v_ty,
                    idx1: si2,
                    line,
                });

                self.push_scope();
                if k_ty.is_heap() {
                    self.heap_scopes.last_mut().unwrap().push(k_loc);
                }
                if v_ty.is_heap() {
                    self.heap_scopes.last_mut().unwrap().push(v_loc);
                }
                self.store_local(k_loc, kr);
                self.store_local(v_loc, vr);

                let scope_depth = self.heap_scopes.len() - 1;
                self.loops.push(LoopTarget {
                    cont_b: BlockId(step_b as u32),
                    break_b: BlockId(exit_b as u32),
                    scope_depth,
                });
                self.stmts(body);
                self.loops.pop();
                self.release_top_scope();
                self.set_term(Term::Jump(BlockId(step_b as u32)));

                self.cur = step_b;
                let xi = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: xi,
                    local: idx_loc,
                });
                let one = self.reg(Ty::I64);
                self.emit(Inst::ConstI { dst: one, v: 1 });
                let ni = self.reg(Ty::I64);
                self.emit(Inst::Bin {
                    dst: ni,
                    op: BinKind::IAdd,
                    a: xi,
                    b: one,
                    line,
                });
                self.store_local(idx_loc, ni);
                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = exit_b;
                self.emit(Inst::ReleaseLocal { local: snap_loc });
            }
            TStmtKind::Ask {
                prompt,
                target,
                var_name,
                ..
            } => {
                let pr = self.expr(prompt);
                let loc = Local(target.0);
                let ty = self.locals[loc.0 as usize];
                let var_id = self.intern(var_name);
                let d = self.reg(ty);
                self.emit(Inst::Ask {
                    dst: d,
                    ty,
                    prompt: pr,
                    var_name: var_id,
                    line,
                });
                self.release_if_heap(pr, Ty::Str);
                self.emit_check_err();
                if ty.is_heap() {
                    self.heap_scopes.last_mut().unwrap().push(loc);
                }
                self.store_local(loc, d);
            }
            TStmtKind::Return(opt_e) => {
                let rv = opt_e.as_ref().map(|e| self.expr(e));
                self.release_scopes_down_to(0);
                self.emit(Inst::DepthDec);
                self.set_term(Term::ReturnVal(rv));
                let dead = self.new_block();
                self.cur = dead;
            }
            TStmtKind::FuncCall {
                func_idx,
                args,
                result_into,
            } => {
                let mut arg_regs = Vec::with_capacity(args.len());
                for a in args {
                    let t = ir_ty(&a.ty);
                    let r = self.expr(a);
                    arg_regs.push((r, t));
                }
                let rty = self.func_rets[*func_idx as usize];
                let dst = rty.map(|t| self.reg(t));
                self.emit(Inst::Call {
                    dst,
                    func_idx: *func_idx,
                    args: arg_regs,
                });
                self.emit_check_err();
                match (dst, result_into) {
                    (Some(d), Some(VarId(vi))) => {
                        let loc = Local(*vi);
                        if self.locals[loc.0 as usize].is_heap() {
                            self.heap_scopes.last_mut().unwrap().push(loc);
                        }
                        self.store_local(loc, d);
                    }
                    (Some(d), None) => {
                        if let Some(t) = rty {
                            self.release_if_heap(d, t);
                        }
                    }
                    _ => {}
                }
            }
            TStmtKind::CallIndirect {
                callee,
                params,
                ret,
                args,
                result_into,
            } => {
                self.push_scope();
                let callee_r = self.expr(callee);
                let callee_loc = self.local(Ty::Func);
                self.heap_scopes.last_mut().unwrap().push(callee_loc);
                self.store_local(callee_loc, callee_r);
                let mut arg_regs = Vec::with_capacity(args.len());
                for a in args {
                    arg_regs.push(self.expr(a));
                }
                let callee_call_r = self.reg(Ty::Func);
                self.emit(Inst::Load {
                    dst: callee_call_r,
                    local: callee_loc,
                });
                let ir_params: Vec<Ty> = params.iter().map(ir_ty).collect();
                let ir_ret = ret.as_ref().map(ir_ty);
                let dst = ir_ret.map(|t| self.reg(t));
                self.emit(Inst::CallIndirect {
                    dst,
                    callee: callee_call_r,
                    sig: FuncSig {
                        params: ir_params,
                        ret: ir_ret,
                    },
                    args: arg_regs,
                });
                self.emit_check_err();
                self.release_top_scope();
                match (dst, result_into) {
                    (Some(d), Some(VarId(vi))) => {
                        let loc = Local(*vi);
                        if self.locals[loc.0 as usize].is_heap() {
                            self.heap_scopes.last_mut().unwrap().push(loc);
                        }
                        self.store_local(loc, d);
                    }
                    (Some(d), None) => {
                        if let Some(t) = ir_ret {
                            self.release_if_heap(d, t);
                        }
                    }
                    _ => {}
                }
            }
            TStmtKind::ListFilter {
                target,
                pred,
                result_into,
            } => {
                let line = self.line_of(s.span);
                let list_ty = self.locals[target.0 as usize];
                let (elem_kind, elem_print) = match list_ty {
                    Ty::List {
                        elem_kind,
                        elem_print,
                    } => (elem_kind, elem_print),
                    _ => unreachable!("süz hedefi liste olmalı"),
                };
                let elem_ty = match &pred.ty {
                    STy::Is { params, .. } if params.len() == 1 => ir_ty(&params[0]),
                    _ => unreachable!("süz yüklemi tek parametreli iş olmalı"),
                };

                self.push_scope();
                let snap_loc = self.local(list_ty);
                self.heap_scopes.last_mut().unwrap().push(snap_loc);
                let orig = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: orig,
                    local: Local(target.0),
                });
                self.emit(Inst::Retain { ptr: orig });
                self.store_local(snap_loc, orig);

                let pred_r = self.expr(pred);
                let pred_loc = self.local(Ty::Func);
                self.heap_scopes.last_mut().unwrap().push(pred_loc);
                self.store_local(pred_loc, pred_r);

                let res_loc = self.local(list_ty);
                self.heap_scopes.last_mut().unwrap().push(res_loc);
                let res_init = self.reg(list_ty);
                self.emit(Inst::ListNew {
                    dst: res_init,
                    elem_kind,
                    elem_print,
                });
                self.store_local(res_loc, res_init);

                let len_r = self.reg(Ty::I64);
                let snap_r = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: snap_r,
                    local: snap_loc,
                });
                self.emit(Inst::ListLen {
                    dst: len_r,
                    list: snap_r,
                });
                let len_loc = self.local(Ty::I64);
                self.store_local(len_loc, len_r);

                let idx_loc = self.local(Ty::I64);
                let one_init = self.reg(Ty::I64);
                self.emit(Inst::ConstI {
                    dst: one_init,
                    v: 1,
                });
                self.store_local(idx_loc, one_init);

                let cond_b = self.new_block();
                let body_b = self.new_block();
                let push_b = self.new_block();
                let step_b = self.new_block();
                let exit_b = self.new_block();

                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = cond_b;
                let ci = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: ci,
                    local: idx_loc,
                });
                let cl = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cl,
                    local: len_loc,
                });
                let cmp = self.reg(Ty::Bool);
                self.emit(Inst::Cmp {
                    dst: cmp,
                    op: CmpKind::Le,
                    ty: Ty::I64,
                    a: ci,
                    b: cl,
                });
                self.set_term(Term::Branch {
                    cond: cmp,
                    then_: BlockId(body_b as u32),
                    else_: BlockId(exit_b as u32),
                });

                self.cur = body_b;
                let sl = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: sl,
                    local: snap_loc,
                });
                let si = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: si,
                    local: idx_loc,
                });
                let elem_r = self.reg(elem_ty);
                self.emit(Inst::ListGet {
                    dst: elem_r,
                    list: sl,
                    elem_ty,
                    idx1: si,
                    line,
                });
                self.push_scope();
                let elem_loc = self.local(elem_ty);
                if elem_ty.is_heap() {
                    self.heap_scopes.last_mut().unwrap().push(elem_loc);
                }
                self.store_local(elem_loc, elem_r);

                let arg_r = self.reg(elem_ty);
                self.emit(Inst::Load {
                    dst: arg_r,
                    local: elem_loc,
                });
                if elem_ty.is_heap() {
                    self.emit(Inst::Retain { ptr: arg_r });
                }
                let pred_call_r = self.reg(Ty::Func);
                self.emit(Inst::Load {
                    dst: pred_call_r,
                    local: pred_loc,
                });
                let keep_r = self.reg(Ty::Bool);
                self.emit(Inst::CallIndirect {
                    dst: Some(keep_r),
                    callee: pred_call_r,
                    sig: FuncSig {
                        params: vec![elem_ty],
                        ret: Some(Ty::Bool),
                    },
                    args: vec![arg_r],
                });
                self.emit_check_err();
                self.set_term(Term::Branch {
                    cond: keep_r,
                    then_: BlockId(push_b as u32),
                    else_: BlockId(step_b as u32),
                });

                self.cur = push_b;
                let push_elem = self.reg(elem_ty);
                self.emit(Inst::Load {
                    dst: push_elem,
                    local: elem_loc,
                });
                self.emit(Inst::ListPush {
                    list_local: res_loc,
                    item: push_elem,
                    item_ty: elem_ty,
                });
                self.set_term(Term::Jump(BlockId(step_b as u32)));

                self.cur = step_b;
                self.release_top_scope();
                let cur_i = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cur_i,
                    local: idx_loc,
                });
                let one = self.reg(Ty::I64);
                self.emit(Inst::ConstI { dst: one, v: 1 });
                let nxt = self.reg(Ty::I64);
                self.emit(Inst::Bin {
                    dst: nxt,
                    op: BinKind::IAdd,
                    a: cur_i,
                    b: one,
                    line,
                });
                self.store_local(idx_loc, nxt);
                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = exit_b;
                let final_res = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: final_res,
                    local: res_loc,
                });
                self.emit(Inst::Retain { ptr: final_res });
                self.release_top_scope();

                let out_loc = Local(result_into.0);
                self.heap_scopes.last_mut().unwrap().push(out_loc);
                self.store_local(out_loc, final_res);
            }
            TStmtKind::ListMap {
                target,
                mapper,
                result_into,
            } => {
                let line = self.line_of(s.span);
                let in_list_ty = self.locals[target.0 as usize];
                let out_list_ty = self.locals[result_into.0 as usize];
                let (out_elem_kind, out_elem_print) = match out_list_ty {
                    Ty::List {
                        elem_kind,
                        elem_print,
                    } => (elem_kind, elem_print),
                    _ => unreachable!("dönüştür sonucu liste olmalı"),
                };
                let (in_elem_ty, out_elem_ty) = match &mapper.ty {
                    STy::Is {
                        params,
                        ret: Some(r),
                    } if params.len() == 1 => (ir_ty(&params[0]), ir_ty(r)),
                    _ => unreachable!("dönüştür işlevi tek parametreli ve dönüşlü olmalı"),
                };

                self.push_scope();
                let snap_loc = self.local(in_list_ty);
                self.heap_scopes.last_mut().unwrap().push(snap_loc);
                let orig = self.reg(in_list_ty);
                self.emit(Inst::Load {
                    dst: orig,
                    local: Local(target.0),
                });
                self.emit(Inst::Retain { ptr: orig });
                self.store_local(snap_loc, orig);

                let map_r = self.expr(mapper);
                let map_loc = self.local(Ty::Func);
                self.heap_scopes.last_mut().unwrap().push(map_loc);
                self.store_local(map_loc, map_r);

                let res_loc = self.local(out_list_ty);
                self.heap_scopes.last_mut().unwrap().push(res_loc);
                let res_init = self.reg(out_list_ty);
                self.emit(Inst::ListNew {
                    dst: res_init,
                    elem_kind: out_elem_kind,
                    elem_print: out_elem_print,
                });
                self.store_local(res_loc, res_init);

                let len_r = self.reg(Ty::I64);
                let snap_r = self.reg(in_list_ty);
                self.emit(Inst::Load {
                    dst: snap_r,
                    local: snap_loc,
                });
                self.emit(Inst::ListLen {
                    dst: len_r,
                    list: snap_r,
                });
                let len_loc = self.local(Ty::I64);
                self.store_local(len_loc, len_r);

                let idx_loc = self.local(Ty::I64);
                let one_init = self.reg(Ty::I64);
                self.emit(Inst::ConstI {
                    dst: one_init,
                    v: 1,
                });
                self.store_local(idx_loc, one_init);

                let cond_b = self.new_block();
                let body_b = self.new_block();
                let exit_b = self.new_block();

                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = cond_b;
                let ci = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: ci,
                    local: idx_loc,
                });
                let cl = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cl,
                    local: len_loc,
                });
                let cmp = self.reg(Ty::Bool);
                self.emit(Inst::Cmp {
                    dst: cmp,
                    op: CmpKind::Le,
                    ty: Ty::I64,
                    a: ci,
                    b: cl,
                });
                self.set_term(Term::Branch {
                    cond: cmp,
                    then_: BlockId(body_b as u32),
                    else_: BlockId(exit_b as u32),
                });

                self.cur = body_b;
                let sl = self.reg(in_list_ty);
                self.emit(Inst::Load {
                    dst: sl,
                    local: snap_loc,
                });
                let si = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: si,
                    local: idx_loc,
                });
                let elem_r = self.reg(in_elem_ty);
                self.emit(Inst::ListGet {
                    dst: elem_r,
                    list: sl,
                    elem_ty: in_elem_ty,
                    idx1: si,
                    line,
                });
                let map_call_r = self.reg(Ty::Func);
                self.emit(Inst::Load {
                    dst: map_call_r,
                    local: map_loc,
                });
                let mapped_r = self.reg(out_elem_ty);
                self.emit(Inst::CallIndirect {
                    dst: Some(mapped_r),
                    callee: map_call_r,
                    sig: FuncSig {
                        params: vec![in_elem_ty],
                        ret: Some(out_elem_ty),
                    },
                    args: vec![elem_r],
                });
                self.emit_check_err();
                self.emit(Inst::ListPush {
                    list_local: res_loc,
                    item: mapped_r,
                    item_ty: out_elem_ty,
                });
                self.release_if_heap(mapped_r, out_elem_ty);

                let cur_i = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cur_i,
                    local: idx_loc,
                });
                let one = self.reg(Ty::I64);
                self.emit(Inst::ConstI { dst: one, v: 1 });
                let nxt = self.reg(Ty::I64);
                self.emit(Inst::Bin {
                    dst: nxt,
                    op: BinKind::IAdd,
                    a: cur_i,
                    b: one,
                    line,
                });
                self.store_local(idx_loc, nxt);
                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = exit_b;
                let final_res = self.reg(out_list_ty);
                self.emit(Inst::Load {
                    dst: final_res,
                    local: res_loc,
                });
                self.emit(Inst::Retain { ptr: final_res });
                self.release_top_scope();

                let out_loc = Local(result_into.0);
                self.heap_scopes.last_mut().unwrap().push(out_loc);
                self.store_local(out_loc, final_res);
            }
            TStmtKind::ListFold {
                target,
                init,
                folder,
                result_into,
            } => {
                let line = self.line_of(s.span);
                let in_list_ty = self.locals[target.0 as usize];
                let acc_ty = ir_ty(&init.ty);
                let elem_ty = match &folder.ty {
                    STy::Is { params, .. } if params.len() == 2 => ir_ty(&params[1]),
                    _ => unreachable!("katla işlevi iki parametreli olmalı"),
                };

                self.push_scope();
                let snap_loc = self.local(in_list_ty);
                self.heap_scopes.last_mut().unwrap().push(snap_loc);
                let orig = self.reg(in_list_ty);
                self.emit(Inst::Load {
                    dst: orig,
                    local: Local(target.0),
                });
                self.emit(Inst::Retain { ptr: orig });
                self.store_local(snap_loc, orig);

                let acc_init_r = self.expr(init);
                let acc_loc = self.local(acc_ty);
                if acc_ty.is_heap() {
                    self.heap_scopes.last_mut().unwrap().push(acc_loc);
                }
                self.store_local(acc_loc, acc_init_r);

                let fold_r = self.expr(folder);
                let fold_loc = self.local(Ty::Func);
                self.heap_scopes.last_mut().unwrap().push(fold_loc);
                self.store_local(fold_loc, fold_r);

                let len_r = self.reg(Ty::I64);
                let snap_r = self.reg(in_list_ty);
                self.emit(Inst::Load {
                    dst: snap_r,
                    local: snap_loc,
                });
                self.emit(Inst::ListLen {
                    dst: len_r,
                    list: snap_r,
                });
                let len_loc = self.local(Ty::I64);
                self.store_local(len_loc, len_r);

                let idx_loc = self.local(Ty::I64);
                let one_init = self.reg(Ty::I64);
                self.emit(Inst::ConstI {
                    dst: one_init,
                    v: 1,
                });
                self.store_local(idx_loc, one_init);

                let cond_b = self.new_block();
                let body_b = self.new_block();
                let exit_b = self.new_block();

                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = cond_b;
                let ci = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: ci,
                    local: idx_loc,
                });
                let cl = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cl,
                    local: len_loc,
                });
                let cmp = self.reg(Ty::Bool);
                self.emit(Inst::Cmp {
                    dst: cmp,
                    op: CmpKind::Le,
                    ty: Ty::I64,
                    a: ci,
                    b: cl,
                });
                self.set_term(Term::Branch {
                    cond: cmp,
                    then_: BlockId(body_b as u32),
                    else_: BlockId(exit_b as u32),
                });

                self.cur = body_b;
                let sl = self.reg(in_list_ty);
                self.emit(Inst::Load {
                    dst: sl,
                    local: snap_loc,
                });
                let si = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: si,
                    local: idx_loc,
                });
                let elem_r = self.reg(elem_ty);
                self.emit(Inst::ListGet {
                    dst: elem_r,
                    list: sl,
                    elem_ty,
                    idx1: si,
                    line,
                });
                let cur_acc = self.reg(acc_ty);
                self.emit(Inst::Load {
                    dst: cur_acc,
                    local: acc_loc,
                });
                if acc_ty.is_heap() {
                    self.emit(Inst::Retain { ptr: cur_acc });
                }
                let fold_call_r = self.reg(Ty::Func);
                self.emit(Inst::Load {
                    dst: fold_call_r,
                    local: fold_loc,
                });
                let new_acc = self.reg(acc_ty);
                self.emit(Inst::CallIndirect {
                    dst: Some(new_acc),
                    callee: fold_call_r,
                    sig: FuncSig {
                        params: vec![acc_ty, elem_ty],
                        ret: Some(acc_ty),
                    },
                    args: vec![cur_acc, elem_r],
                });
                self.emit_check_err();
                self.store_local(acc_loc, new_acc);

                let cur_i = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cur_i,
                    local: idx_loc,
                });
                let one = self.reg(Ty::I64);
                self.emit(Inst::ConstI { dst: one, v: 1 });
                let nxt = self.reg(Ty::I64);
                self.emit(Inst::Bin {
                    dst: nxt,
                    op: BinKind::IAdd,
                    a: cur_i,
                    b: one,
                    line,
                });
                self.store_local(idx_loc, nxt);
                self.set_term(Term::Jump(BlockId(cond_b as u32)));

                self.cur = exit_b;
                let final_acc = self.reg(acc_ty);
                self.emit(Inst::Load {
                    dst: final_acc,
                    local: acc_loc,
                });
                if acc_ty.is_heap() {
                    self.emit(Inst::Retain { ptr: final_acc });
                }
                self.release_top_scope();

                let out_loc = Local(result_into.0);
                if acc_ty.is_heap() {
                    self.heap_scopes.last_mut().unwrap().push(out_loc);
                }
                self.store_local(out_loc, final_acc);
            }
            TStmtKind::Try {
                try_body,
                err_var,
                catch_body,
            } => {
                let catch_b = self.new_block();
                let join_b = self.new_block();

                self.push_scope();
                let depth = self.heap_scopes.len() - 1;
                self.err_targets.push((BlockId(catch_b as u32), depth));
                self.stmts(try_body);
                self.err_targets.pop();
                self.release_top_scope();
                self.set_term(Term::Jump(BlockId(join_b as u32)));

                self.cur = catch_b;
                let err_r = self.reg(Ty::Str);
                self.emit(Inst::TakeErr { dst: err_r });
                self.push_scope();
                let err_loc = Local(err_var.0);
                self.heap_scopes.last_mut().unwrap().push(err_loc);
                self.store_local(err_loc, err_r);
                self.stmts(catch_body);
                self.release_top_scope();
                self.set_term(Term::Jump(BlockId(join_b as u32)));

                self.cur = join_b;
            }
            TStmtKind::FileRead { path, target } => {
                let p = self.expr(path);
                let d = self.reg(Ty::Str);
                self.emit(Inst::FileRead {
                    dst: d,
                    path: p,
                    line,
                });
                self.emit_check_err();
                let loc = Local(target.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::FileWrite {
                content,
                path,
                append,
            } => {
                let p = self.expr(path);
                let c = self.reg(Ty::Str);
                self.emit(Inst::Load {
                    dst: c,
                    local: Local(content.0),
                });
                self.emit(Inst::FileWrite {
                    content: c,
                    path: p,
                    append: *append,
                    line,
                });
                self.emit_check_err();
            }
            TStmtKind::PathDelete { path, is_dir } => {
                let p = self.expr(path);
                self.emit(Inst::PathDelete {
                    path: p,
                    is_dir: *is_dir,
                    line,
                });
                self.emit_check_err();
            }
            TStmtKind::FileCopy { src, dst } => {
                let s_r = self.expr(src);
                let d_r = self.expr(dst);
                self.emit(Inst::FileCopy {
                    src: s_r,
                    dst_path: d_r,
                    line,
                });
                self.emit_check_err();
            }
            TStmtKind::FileRename { old, new } => {
                let o_r = self.expr(old);
                let n_r = self.expr(new);
                self.emit(Inst::FileRename {
                    old_path: o_r,
                    new_path: n_r,
                    line,
                });
                self.emit_check_err();
            }
            TStmtKind::DirCreate { path } => {
                let p = self.expr(path);
                self.emit(Inst::DirCreate { path: p, line });
                self.emit_check_err();
            }
            TStmtKind::DirList { path, target } => {
                let p = self.expr(path);
                let d = self.reg(Ty::List {
                    elem_kind: 3,
                    elem_print: 3,
                });
                self.emit(Inst::DirList {
                    dst: d,
                    path: p,
                    line,
                });
                self.emit_check_err();
                let loc = Local(target.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::TextTransform { target, kind } => {
                let loc = Local(target.0);
                let cur = self.reg(Ty::Str);
                self.emit(Inst::Load {
                    dst: cur,
                    local: loc,
                });
                let d = self.reg(Ty::Str);
                let inst = match kind {
                    kadir_syntax::ast::TextTransformKind::Upper => {
                        Inst::TextUpper { dst: d, text: cur }
                    }
                    kadir_syntax::ast::TextTransformKind::Lower => {
                        Inst::TextLower { dst: d, text: cur }
                    }
                    kadir_syntax::ast::TextTransformKind::Trim => {
                        Inst::TextTrim { dst: d, text: cur }
                    }
                };
                self.emit(inst);
                self.store_local(loc, d);
            }
            TStmtKind::TextReplace { target, old, new } => {
                let o = self.expr(old);
                let n = self.expr(new);
                let loc = Local(target.0);
                let cur = self.reg(Ty::Str);
                self.emit(Inst::Load {
                    dst: cur,
                    local: loc,
                });
                let d = self.reg(Ty::Str);
                self.emit(Inst::TextReplace {
                    dst: d,
                    text: cur,
                    old: o,
                    new: n,
                });
                self.release_if_heap(o, Ty::Str);
                self.release_if_heap(n, Ty::Str);
                self.store_local(loc, d);
            }
            TStmtKind::TextSplit {
                target,
                sep,
                result,
            } => {
                let s_r = self.expr(sep);
                let cur = self.reg(Ty::Str);
                self.emit(Inst::Load {
                    dst: cur,
                    local: Local(target.0),
                });
                let d = self.reg(Ty::List {
                    elem_kind: 3,
                    elem_print: 3,
                });
                self.emit(Inst::TextSplit {
                    dst: d,
                    text: cur,
                    sep: s_r,
                });
                self.release_if_heap(s_r, Ty::Str);
                let loc = Local(result.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::NowTime { kind, target } => {
                let d = self.reg(Ty::Str);
                let inst = match kind {
                    kadir_syntax::ast::NowTimeKind::Date => Inst::NowDate { dst: d },
                    kadir_syntax::ast::NowTimeKind::Time => Inst::NowTime { dst: d },
                    kadir_syntax::ast::NowTimeKind::TimeZone => Inst::TimeZone { dst: d },
                };
                self.emit(inst);
                let loc = Local(target.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::TimeAdd {
                target,
                amount,
                is_hours,
                result,
            } => {
                let amt_r = self.expr(amount);
                let cur = self.reg(Ty::Str);
                self.emit(Inst::Load {
                    dst: cur,
                    local: Local(target.0),
                });
                let d = self.reg(Ty::Str);
                if *is_hours {
                    self.emit(Inst::TimeAddHours {
                        dst: d,
                        time: cur,
                        hours: amt_r,
                        line,
                    });
                } else {
                    self.emit(Inst::DateAddDays {
                        dst: d,
                        date: cur,
                        days: amt_r,
                        line,
                    });
                }
                self.emit_check_err();
                let loc = Local(result.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::DateDiff { t1, t2, result } => {
                let r1 = self.expr(t1);
                let r2 = self.expr(t2);
                let d = self.reg(Ty::I64);
                self.emit(Inst::DateDiffDays {
                    dst: d,
                    t1: r1,
                    t2: r2,
                    line,
                });
                self.release_if_heap(r1, Ty::Str);
                self.release_if_heap(r2, Ty::Str);
                self.emit_check_err();
                self.store_local(Local(result.0), d);
            }
            TStmtKind::JsonParse { text, target } => {
                let tr = self.expr(text);
                let d = self.reg(Ty::Json);
                self.emit(Inst::JsonParse {
                    dst: d,
                    text: tr,
                    line,
                });
                self.release_if_heap(tr, Ty::Str);
                self.emit_check_err();
                let loc = Local(target.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::JsonStringify { json, target } => {
                let jr = self.reg(Ty::Json);
                self.emit(Inst::Load {
                    dst: jr,
                    local: Local(json.0),
                });
                let d = self.reg(Ty::Str);
                self.emit(Inst::JsonStringify { dst: d, json: jr });
                let loc = Local(target.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::JsonSetField { target, key, value } => {
                let kr = self.expr(key);
                let val_ty = ir_ty(&value.ty);
                let vr = self.expr(value);
                self.emit(Inst::JsonSetField {
                    json_local: Local(target.0),
                    key: kr,
                    val: vr,
                    val_ty,
                    line,
                });
                self.release_if_heap(kr, Ty::Str);
                self.release_if_heap(vr, val_ty);
                self.emit_check_err();
            }
            TStmtKind::JsonPush { target, item } => {
                let val_ty = ir_ty(&item.ty);
                let vr = self.expr(item);
                self.emit(Inst::JsonPush {
                    json_local: Local(target.0),
                    val: vr,
                    val_ty,
                    line,
                });
                self.release_if_heap(vr, val_ty);
                self.emit_check_err();
            }
            TStmtKind::JsonRemove { target, key } => {
                let kr = self.expr(key);
                self.emit(Inst::JsonRemove {
                    json_local: Local(target.0),
                    key: kr,
                    line,
                });
                self.release_if_heap(kr, Ty::Str);
                self.emit_check_err();
            }
            TStmtKind::HttpRequest {
                method,
                url,
                body,
                is_json,
                target,
            } => {
                let m_id = self.intern(method);
                let mr = self.reg(Ty::Str);
                self.emit(Inst::ConstStr { dst: mr, id: m_id });
                let ur = self.expr(url);
                let (br, body_is_heap) = match body {
                    Some(b) if b.ty == STy::Json => {
                        let jr = self.expr(b);
                        let sr = self.reg(Ty::Str);
                        self.emit(Inst::JsonStringify { dst: sr, json: jr });
                        self.release_if_heap(jr, Ty::Json);
                        (Some(sr), true)
                    }
                    Some(b) => (Some(self.expr(b)), true),
                    None => (None, false),
                };
                let ct_r = if *is_json {
                    let cid = self.intern("application/json");
                    let r = self.reg(Ty::Str);
                    self.emit(Inst::ConstStr { dst: r, id: cid });
                    Some(r)
                } else {
                    None
                };
                let d = self.reg(Ty::HttpResp);
                self.emit(Inst::HttpRequest {
                    dst: d,
                    method: mr,
                    url: ur,
                    body: br,
                    ct: ct_r,
                    line,
                });
                self.release_if_heap(ur, Ty::Str);
                if body_is_heap && let Some(b_reg) = br {
                    self.release_if_heap(b_reg, Ty::Str);
                }
                self.emit_check_err();
                let loc = Local(target.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::HttpRespField {
                resp,
                is_status,
                target,
            } => {
                let rr = self.reg(Ty::HttpResp);
                self.emit(Inst::Load {
                    dst: rr,
                    local: Local(resp.0),
                });
                if *is_status {
                    let d = self.reg(Ty::I64);
                    self.emit(Inst::HttpRespStatus { dst: d, resp: rr });
                    self.store_local(Local(target.0), d);
                } else {
                    let d = self.reg(Ty::Str);
                    self.emit(Inst::HttpRespBody { dst: d, resp: rr });
                    let loc = Local(target.0);
                    self.heap_scopes.last_mut().unwrap().push(loc);
                    self.store_local(loc, d);
                }
            }
            TStmtKind::HttpServerNew => {
                let d = self.reg(Ty::I64);
                self.emit(Inst::HttpServerNew { dst: d });
                let loc = self.local(Ty::I64);
                self.store_local(loc, d);
                self.http_server_local = Some(loc);
            }
            TStmtKind::HttpRoute {
                method,
                path,
                handler_func_idx,
            } => {
                let srv_loc = self.http_server_local.unwrap_or_else(|| {
                    let d = self.reg(Ty::I64);
                    self.emit(Inst::HttpServerNew { dst: d });
                    let loc = self.local(Ty::I64);
                    self.store_local(loc, d);
                    self.http_server_local = Some(loc);
                    loc
                });
                let sr = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: sr,
                    local: srv_loc,
                });
                let m_id = self.intern(method);
                let mr = self.reg(Ty::Str);
                self.emit(Inst::ConstStr { dst: mr, id: m_id });
                let p_id = self.intern(path);
                let pr = self.reg(Ty::Str);
                self.emit(Inst::ConstStr { dst: pr, id: p_id });
                self.emit(Inst::HttpRoute {
                    server: sr,
                    method: mr,
                    path: pr,
                    handler_func_idx: *handler_func_idx,
                });
            }
            TStmtKind::HttpReply {
                status,
                body,
                is_json,
            } => {
                let istek_r = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: istek_r,
                    local: Local(0),
                });
                let st_r = match status {
                    Some(e) => self.expr(e),
                    None => {
                        let r = self.reg(Ty::I64);
                        self.emit(Inst::ConstI { dst: r, v: 200 });
                        r
                    }
                };
                let body_r = if *is_json {
                    let jr = self.expr(body);
                    let sr = self.reg(Ty::Str);
                    self.emit(Inst::JsonStringify { dst: sr, json: jr });
                    self.release_if_heap(jr, Ty::Json);
                    sr
                } else {
                    self.expr(body)
                };
                let ct_id = self.intern(if *is_json {
                    "application/json; charset=utf-8"
                } else {
                    "text/plain; charset=utf-8"
                });
                let ct_r = self.reg(Ty::Str);
                self.emit(Inst::ConstStr {
                    dst: ct_r,
                    id: ct_id,
                });
                self.emit(Inst::HttpReply {
                    istek: istek_r,
                    status: st_r,
                    body: body_r,
                    ct: ct_r,
                });
                self.release_if_heap(body_r, Ty::Str);
            }
            TStmtKind::HttpServe { port, port_out } => {
                let srv_loc = self.http_server_local.unwrap_or_else(|| {
                    let d = self.reg(Ty::I64);
                    self.emit(Inst::HttpServerNew { dst: d });
                    let loc = self.local(Ty::I64);
                    self.store_local(loc, d);
                    self.http_server_local = Some(loc);
                    loc
                });
                let sr = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: sr,
                    local: srv_loc,
                });
                let pr = self.expr(port);
                if let Some(po) = port_out {
                    let d = self.reg(Ty::I64);
                    self.emit(Inst::HttpServeBg {
                        dst_port: d,
                        server: sr,
                        port: pr,
                        line,
                    });
                    self.emit_check_err();
                    self.store_local(Local(po.0), d);
                } else {
                    self.emit(Inst::HttpServeWait {
                        server: sr,
                        port: pr,
                        line,
                    });
                    self.emit_check_err();
                }
            }
            TStmtKind::HttpServerStop => {
                if let Some(srv_loc) = self.http_server_local {
                    let sr = self.reg(Ty::I64);
                    self.emit(Inst::Load {
                        dst: sr,
                        local: srv_loc,
                    });
                    self.emit(Inst::HttpServerStop { server: sr });
                }
            }
            TStmtKind::WsConnect { url, target } => {
                let ur = self.expr(url);
                let d = self.reg(Ty::I64);
                self.emit(Inst::WsConnect {
                    dst: d,
                    url: ur,
                    line,
                });
                self.release_if_heap(ur, Ty::Str);
                self.emit_check_err();
                self.store_local(Local(target.0), d);
            }
            TStmtKind::WsSend { conn, msg } => {
                let cr = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cr,
                    local: Local(conn.0),
                });
                let mr = self.expr(msg);
                self.emit(Inst::WsSend {
                    conn: cr,
                    msg: mr,
                    line,
                });
                self.release_if_heap(mr, Ty::Str);
                self.emit_check_err();
            }
            TStmtKind::WsRecv { conn, target } => {
                let cr = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cr,
                    local: Local(conn.0),
                });
                let d = self.reg(Ty::Str);
                self.emit(Inst::WsRecv {
                    dst: d,
                    conn: cr,
                    line,
                });
                self.emit_check_err();
                let loc = Local(target.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::WsClose { conn } => {
                let cr = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: cr,
                    local: Local(conn.0),
                });
                self.emit(Inst::WsClose { conn: cr });
            }
            TStmtKind::DbConnect { path, target } => {
                let pr = self.expr(path);
                let d = self.reg(Ty::I64);
                self.emit(Inst::DbConnect {
                    dst: d,
                    path: pr,
                    line,
                });
                self.release_if_heap(pr, Ty::Str);
                self.emit_check_err();
                self.store_local(Local(target.0), d);
            }
            TStmtKind::DbExec { db, sql, params } => {
                let dr = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: dr,
                    local: Local(db.0),
                });
                let sr = self.expr(sql);
                let (pr, pty) = match params {
                    Some(p) => (Some(self.expr(p)), Some(ir_ty(&p.ty))),
                    None => (None, None),
                };
                self.emit(Inst::DbExec {
                    db: dr,
                    sql: sr,
                    params: pr,
                    line,
                });
                self.release_if_heap(sr, Ty::Str);
                if let (Some(r), Some(t)) = (pr, pty) {
                    self.release_if_heap(r, t);
                }
                self.emit_check_err();
            }
            TStmtKind::DbQuery {
                db,
                sql,
                params,
                target,
            } => {
                let dr = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: dr,
                    local: Local(db.0),
                });
                let sr = self.expr(sql);
                let (pr, pty) = match params {
                    Some(p) => (Some(self.expr(p)), Some(ir_ty(&p.ty))),
                    None => (None, None),
                };
                let d = self.reg(Ty::Json);
                self.emit(Inst::DbQuery {
                    dst: d,
                    db: dr,
                    sql: sr,
                    params: pr,
                    line,
                });
                self.release_if_heap(sr, Ty::Str);
                if let (Some(r), Some(t)) = (pr, pty) {
                    self.release_if_heap(r, t);
                }
                self.emit_check_err();
                let loc = Local(target.0);
                self.heap_scopes.last_mut().unwrap().push(loc);
                self.store_local(loc, d);
            }
            TStmtKind::DbTx { db, op } => {
                let dr = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: dr,
                    local: Local(db.0),
                });
                let op_u8 = match op {
                    kadir_syntax::ast::DbTxOp::Begin => 0,
                    kadir_syntax::ast::DbTxOp::Commit => 1,
                    kadir_syntax::ast::DbTxOp::Rollback => 2,
                };
                self.emit(Inst::DbTx {
                    db: dr,
                    op: op_u8,
                    line,
                });
                self.emit_check_err();
            }
            TStmtKind::DbClose { db } => {
                let dr = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: dr,
                    local: Local(db.0),
                });
                self.emit(Inst::DbClose { db: dr });
            }
            TStmtKind::GuiApp { name, body } => {
                let nr = name.as_ref().map(|e| self.expr(e));
                self.emit(Inst::GuiInit { name: nr });
                if let Some(r) = nr {
                    self.release_if_heap(r, Ty::Str);
                }
                self.stmts(body);
            }
            TStmtKind::GuiWindowProp {
                title,
                width,
                height,
            } => {
                let tr = title.as_ref().map(|e| self.expr(e));
                let wr = width.as_ref().map(|e| self.expr(e));
                let hr = height.as_ref().map(|e| self.expr(e));
                self.emit(Inst::GuiWindowProp {
                    title: tr,
                    width: wr,
                    height: hr,
                });
                if let Some(r) = tr {
                    self.release_if_heap(r, Ty::Str);
                }
            }
            TStmtKind::GuiAddWidget { kind, text, hint } => {
                let tr = self.expr(text);
                let hr = hint.as_ref().map(|e| self.expr(e));
                match kind {
                    kadir_syntax::ast::GuiWidgetKind::Label => {
                        self.emit(Inst::GuiAddLabel { text: tr });
                    }
                    kadir_syntax::ast::GuiWidgetKind::Button => {
                        self.emit(Inst::GuiAddButton { text: tr });
                    }
                    kadir_syntax::ast::GuiWidgetKind::TextInput => {
                        self.emit(Inst::GuiAddTextInput { name: tr, hint: hr });
                    }
                    kadir_syntax::ast::GuiWidgetKind::Checkbox => {
                        self.emit(Inst::GuiAddCheckbox { text: tr });
                    }
                }
                self.release_if_heap(tr, Ty::Str);
                if let Some(r) = hr {
                    self.release_if_heap(r, Ty::Str);
                }
            }
            TStmtKind::GuiOnClick {
                button,
                handler_func_idx,
            } => {
                let br = self.expr(button);
                self.emit(Inst::GuiOnClick {
                    button: br,
                    handler_func_idx: *handler_func_idx,
                });
                self.release_if_heap(br, Ty::Str);
            }
            TStmtKind::GuiLifecycle {
                kind,
                handler_func_idx,
            } => {
                let k = match kind {
                    kadir_syntax::ast::GuiLifecycleKind::OnOpen => 0,
                    kadir_syntax::ast::GuiLifecycleKind::OnBackground => 1,
                    kadir_syntax::ast::GuiLifecycleKind::OnResume => 2,
                    kadir_syntax::ast::GuiLifecycleKind::OnClose => 3,
                };
                self.emit(Inst::GuiLifecycle {
                    kind: k,
                    handler_func_idx: *handler_func_idx,
                });
            }
            TStmtKind::GuiMessage(msg) => {
                let mr = self.expr(msg);
                self.emit(Inst::GuiMessage { msg: mr });
                self.release_if_heap(mr, Ty::Str);
            }
            TStmtKind::GuiRun => {
                self.emit(Inst::GuiRun);
            }
            TStmtKind::GameApp(body) => {
                self.emit(Inst::GameNew);
                self.stmts(body);
            }
            TStmtKind::GameWindowProp {
                title,
                width,
                height,
            } => {
                let tr = title.as_ref().map(|e| self.expr(e));
                let wr = width.as_ref().map(|e| self.expr(e));
                let hr = height.as_ref().map(|e| self.expr(e));
                self.emit(Inst::GameWindowProp {
                    title: tr,
                    width: wr,
                    height: hr,
                });
                if let Some(r) = tr {
                    self.release_if_heap(r, Ty::Str);
                }
            }
            TStmtKind::GameEntity {
                name,
                x,
                y,
                w,
                h,
                color,
            } => {
                let nid = self.intern(name);
                let nr = self.reg(Ty::Str);
                self.emit(Inst::ConstStr { dst: nr, id: nid });
                let xr = self.expr(x);
                let yr = self.expr(y);
                let wr = self.expr(w);
                let hr = self.expr(h);
                let cr = self.expr(color);
                self.emit(Inst::GameEntity {
                    name: nr,
                    x: xr,
                    y: yr,
                    w: wr,
                    h: hr,
                    color: cr,
                });
                self.release_if_heap(cr, Ty::Str);
            }
            TStmtKind::GameLoop { handler_func_idx } => {
                self.emit(Inst::GameLoop {
                    handler_func_idx: *handler_func_idx,
                });
            }
            TStmtKind::GameClear(color) => {
                let cr = self.expr(color);
                self.emit(Inst::GameClear { color: cr });
                self.release_if_heap(cr, Ty::Str);
            }
            TStmtKind::GameDrawEntity(name) => {
                let nid = self.intern(name);
                let nr = self.reg(Ty::Str);
                self.emit(Inst::ConstStr { dst: nr, id: nid });
                self.emit(Inst::GameDrawEntity { name: nr });
            }
            TStmtKind::GameDrawText { text, x, y } => {
                let tr = self.expr(text);
                let xr = match x {
                    Some(e) => self.expr(e),
                    None => {
                        let r = self.reg(Ty::F64);
                        self.emit(Inst::ConstF { dst: r, v: 20.0 });
                        r
                    }
                };
                let yr = match y {
                    Some(e) => self.expr(e),
                    None => {
                        let r = self.reg(Ty::F64);
                        self.emit(Inst::ConstF { dst: r, v: 20.0 });
                        r
                    }
                };
                self.emit(Inst::GameDrawText {
                    text: tr,
                    x: xr,
                    y: yr,
                });
                self.release_if_heap(tr, Ty::Str);
            }
            TStmtKind::GameMoveEntity { name, dir, amount } => {
                let nid = self.intern(name);
                let nr = self.reg(Ty::Str);
                self.emit(Inst::ConstStr { dst: nr, id: nid });
                let ar = self.expr(amount);
                let zero = self.reg(Ty::F64);
                self.emit(Inst::ConstF { dst: zero, v: 0.0 });
                let mut neg = || {
                    let r = self.reg(Ty::F64);
                    self.emit(Inst::FNeg { dst: r, a: ar });
                    r
                };
                let (dx, dy) = match dir {
                    kadir_syntax::ast::GameDir::Right => (ar, zero),
                    kadir_syntax::ast::GameDir::Left => (neg(), zero),
                    kadir_syntax::ast::GameDir::Down => (zero, ar),
                    kadir_syntax::ast::GameDir::Up => (zero, neg()),
                };
                self.emit(Inst::GameMoveEntity { name: nr, dx, dy });
            }
            TStmtKind::GamePlaySound(snd) => {
                let sr = self.expr(snd);
                self.emit(Inst::GamePlaySound { sound: sr });
                self.release_if_heap(sr, Ty::Str);
            }
            TStmtKind::GameStart => {
                self.emit(Inst::GameStart);
            }
            TStmtKind::GameStop => {
                self.emit(Inst::GameStop);
            }
            TStmtKind::RecordFieldUpdate {
                target_var,
                path,
                value,
            } => {
                let val_ir_ty = ir_ty(&value.ty);
                let val_reg = self.expr(value);
                let root_rec_id = path[0].0;
                let root_ty = Ty::Record(root_rec_id);
                let root_reg = self.reg(root_ty);
                self.emit(Inst::Load {
                    dst: root_reg,
                    local: Local(target_var.0),
                });
                let uniq_root = self.reg(root_ty);
                self.emit(Inst::RecordUnique {
                    dst: uniq_root,
                    rec: root_reg,
                    record_id: root_rec_id,
                });
                self.emit(Inst::Store {
                    local: Local(target_var.0),
                    src: uniq_root,
                });
                let mut cur_rec = uniq_root;
                for (_, fidx, fty) in path.iter().take(path.len() - 1) {
                    let STy::Kayit(child_id) = *fty else {
                        unreachable!("ara alan kayıt olmalı");
                    };
                    let next_rec = self.reg(Ty::Record(child_id));
                    self.emit(Inst::RecordOpenChild {
                        dst: next_rec,
                        parent: cur_rec,
                        field_idx: *fidx,
                        child_record_id: child_id,
                    });
                    cur_rec = next_rec;
                }
                let (leaf_rec_id, leaf_fidx, _) = &path[path.len() - 1];
                let leaf_out = self.reg(Ty::Record(*leaf_rec_id));
                self.emit(Inst::RecordSetReg {
                    dst: leaf_out,
                    rec: cur_rec,
                    field_idx: *leaf_fidx,
                    item: val_reg,
                    item_ty: val_ir_ty,
                });
                self.release_if_heap(val_reg, val_ir_ty);
            }
        }
    }

    fn expr(&mut self, e: &TExpr) -> Reg {
        let line = self.line_of(e.span);
        match &e.kind {
            TExprKind::Int(v) => {
                let d = self.reg(Ty::I64);
                self.emit(Inst::ConstI { dst: d, v: *v });
                d
            }
            TExprKind::Float(v) => {
                let d = self.reg(Ty::F64);
                self.emit(Inst::ConstF { dst: d, v: *v });
                d
            }
            TExprKind::Bool(v) => {
                let d = self.reg(Ty::Bool);
                self.emit(Inst::ConstB { dst: d, v: *v });
                d
            }
            TExprKind::Str(s) => {
                let id = self.intern(s);
                let d = self.reg(Ty::Str);
                self.emit(Inst::ConstStr { dst: d, id });
                d
            }
            TExprKind::Var(VarId(i)) => {
                let t = self.locals[*i as usize];
                let d = self.reg(t);
                self.emit(Inst::Load {
                    dst: d,
                    local: Local(*i),
                });
                if t.is_heap() {
                    self.emit(Inst::Retain { ptr: d });
                }
                d
            }
            TExprKind::EmptyList => {
                let Ty::List {
                    elem_kind,
                    elem_print,
                } = ir_ty(&e.ty)
                else {
                    unreachable!()
                };
                let d = self.reg(Ty::List {
                    elem_kind,
                    elem_print,
                });
                self.emit(Inst::ListNew {
                    dst: d,
                    elem_kind,
                    elem_print,
                });
                d
            }
            TExprKind::EmptyDict => {
                let Ty::Dict {
                    key_kind,
                    val_kind,
                    key_print,
                    val_print,
                } = ir_ty(&e.ty)
                else {
                    unreachable!()
                };
                let d = self.reg(Ty::Dict {
                    key_kind,
                    val_kind,
                    key_print,
                    val_print,
                });
                self.emit(Inst::DictNew {
                    dst: d,
                    key_kind,
                    val_kind,
                    key_print,
                    val_print,
                });
                d
            }
            TExprKind::DictIndex { target, key } => {
                let dict_ty = ir_ty(&target.ty);
                let val_ty = ir_ty(&e.ty);
                let key_ty = ir_ty(&key.ty);
                let dr = self.expr(target);
                let kr = self.expr(key);
                let d = self.reg(val_ty);
                self.emit(Inst::DictGet {
                    dst: d,
                    dict: dr,
                    val_ty,
                    key: kr,
                    key_ty,
                    line,
                });
                self.release_if_heap(dr, dict_ty);
                self.release_if_heap(kr, key_ty);
                self.emit_check_err();
                d
            }
            TExprKind::DictLen(VarId(i)) => {
                let dict_ty = self.locals[*i as usize];
                let dr = self.reg(dict_ty);
                self.emit(Inst::Load {
                    dst: dr,
                    local: Local(*i),
                });
                let d = self.reg(Ty::I64);
                self.emit(Inst::DictLen { dst: d, dict: dr });
                d
            }
            TExprKind::DictContains { container, key } => {
                let dict_ty = self.locals[container.0 as usize];
                let dr = self.reg(dict_ty);
                self.emit(Inst::Load {
                    dst: dr,
                    local: Local(container.0),
                });
                let key_ty = ir_ty(&key.ty);
                let kr = self.expr(key);
                let d = self.reg(Ty::Bool);
                self.emit(Inst::DictContains {
                    dst: d,
                    dict: dr,
                    key: kr,
                    key_ty,
                });
                self.release_if_heap(kr, key_ty);
                d
            }
            TExprKind::ListLit(items) => {
                let list_ty = ir_ty(&e.ty);
                let Ty::List {
                    elem_kind,
                    elem_print,
                } = list_ty
                else {
                    unreachable!()
                };
                let tmp = self.local(list_ty);
                let d = self.reg(list_ty);
                self.emit(Inst::ListNew {
                    dst: d,
                    elem_kind,
                    elem_print,
                });
                self.store_local(tmp, d);
                for it in items {
                    let it_ty = ir_ty(&it.ty);
                    let r = self.expr(it);
                    self.emit(Inst::ListPush {
                        list_local: tmp,
                        item: r,
                        item_ty: it_ty,
                    });
                    self.release_if_heap(r, it_ty);
                }
                let out = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: out,
                    local: tmp,
                });
                out
            }
            TExprKind::Index { target, index } => {
                let list_ty = ir_ty(&target.ty);
                let elem_ty = ir_ty(&e.ty);
                let lr = self.expr(target);
                let idx = self.expr(index);
                let d = self.reg(elem_ty);
                self.emit(Inst::ListGet {
                    dst: d,
                    list: lr,
                    elem_ty,
                    idx1: idx,
                    line,
                });
                self.release_if_heap(lr, list_ty);
                self.emit_check_err();
                d
            }
            TExprKind::ListLen(VarId(i)) => {
                let list_ty = self.locals[*i as usize];
                let lr = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: lr,
                    local: Local(*i),
                });
                let d = self.reg(Ty::I64);
                self.emit(Inst::ListLen { dst: d, list: lr });
                d
            }
            TExprKind::Contains { container, item } => {
                let list_ty = self.locals[container.0 as usize];
                let lr = self.reg(list_ty);
                self.emit(Inst::Load {
                    dst: lr,
                    local: Local(container.0),
                });
                let it_ty = ir_ty(&item.ty);
                let ir = self.expr(item);
                let d = self.reg(Ty::Bool);
                self.emit(Inst::ListContains {
                    dst: d,
                    list: lr,
                    item: ir,
                    item_ty: it_ty,
                });
                self.release_if_heap(ir, it_ty);
                d
            }
            TExprKind::Neg(inner) => {
                let a = self.expr(inner);
                if e.ty == STy::Tam {
                    let d = self.reg(Ty::I64);
                    self.emit(Inst::INeg { dst: d, a, line });
                    self.emit_check_err();
                    d
                } else {
                    let d = self.reg(Ty::F64);
                    self.emit(Inst::FNeg { dst: d, a });
                    d
                }
            }
            TExprKind::Not(inner) => {
                let a = self.expr(inner);
                let d = self.reg(Ty::Bool);
                self.emit(Inst::Not { dst: d, a });
                d
            }
            TExprKind::IntToFloat(inner) => {
                let a = self.expr(inner);
                let d = self.reg(Ty::F64);
                self.emit(Inst::IToF { dst: d, a });
                d
            }
            TExprKind::Cmp(op, oty, l, r) => {
                let ty = ir_ty(oty);
                let (a, b) = (self.expr(l), self.expr(r));
                let d = self.reg(Ty::Bool);
                let op = match op {
                    CmpOp::Gt => CmpKind::Gt,
                    CmpOp::Lt => CmpKind::Lt,
                    CmpOp::Ge => CmpKind::Ge,
                    CmpOp::Le => CmpKind::Le,
                    CmpOp::Eq => CmpKind::Eq,
                    CmpOp::Ne => CmpKind::Ne,
                };
                self.emit(Inst::Cmp {
                    dst: d,
                    op,
                    ty,
                    a,
                    b,
                });
                self.release_if_heap(a, ty);
                self.release_if_heap(b, ty);
                d
            }
            TExprKind::Bin(TBin::And | TBin::Or, l, r) => self.short_circuit(e, l, r),
            TExprKind::Bin(op, l, r) => {
                let (a, b) = (self.expr(l), self.expr(r));
                let (kind, ty) = match (op, &e.ty) {
                    (TBin::Add, STy::Tam) => (BinKind::IAdd, Ty::I64),
                    (TBin::Sub, STy::Tam) => (BinKind::ISub, Ty::I64),
                    (TBin::Mul, STy::Tam) => (BinKind::IMul, Ty::I64),
                    (TBin::Add, _) => (BinKind::FAdd, Ty::F64),
                    (TBin::Sub, _) => (BinKind::FSub, Ty::F64),
                    (TBin::Mul, _) => (BinKind::FMul, Ty::F64),
                    (TBin::Div, _) => (BinKind::FDiv, Ty::F64),
                    (TBin::FloorDiv, _) => (BinKind::IFloorDiv, Ty::I64),
                    (TBin::Rem, _) => (BinKind::IRem, Ty::I64),
                    (TBin::And | TBin::Or, _) => unreachable!(),
                };
                let d = self.reg(ty);
                self.emit(Inst::Bin {
                    dst: d,
                    op: kind,
                    a,
                    b,
                    line,
                });
                if matches!(
                    kind,
                    BinKind::IAdd
                        | BinKind::ISub
                        | BinKind::IMul
                        | BinKind::IFloorDiv
                        | BinKind::IRem
                        | BinKind::FDiv
                ) {
                    self.emit_check_err();
                }
                d
            }
            TExprKind::TextLen(VarId(i)) => {
                let r = self.reg(Ty::Str);
                self.emit(Inst::Load {
                    dst: r,
                    local: Local(*i),
                });
                let d = self.reg(Ty::I64);
                self.emit(Inst::TextLen { dst: d, text: r });
                d
            }
            TExprKind::RecordNew {
                record_id,
                field_types,
                values,
            } => {
                let elem_kinds: Vec<u8> = field_types.iter().map(|t| elem_info(t).0).collect();
                let rty = Ty::Record(*record_id);
                let mut cur = self.reg(rty);
                self.emit(Inst::RecordNew {
                    dst: cur,
                    record_id: *record_id,
                    elem_kinds,
                });
                for (idx, val) in values.iter().enumerate() {
                    let vr = self.expr(val);
                    let fty = ir_ty(&field_types[idx]);
                    let next = self.reg(rty);
                    self.emit(Inst::RecordSetReg {
                        dst: next,
                        rec: cur,
                        field_idx: idx as u32,
                        item: vr,
                        item_ty: fty,
                    });
                    self.release_if_heap(vr, fty);
                    cur = next;
                }
                cur
            }
            TExprKind::EnumNew {
                enum_id,
                tag,
                field_types,
                values,
            } => {
                let elem_kinds: Vec<u8> = field_types.iter().map(|t| elem_info(t).0).collect();
                let ety = Ty::Enum(*enum_id);
                let mut cur = self.reg(ety);
                self.emit(Inst::EnumNew {
                    dst: cur,
                    enum_id: *enum_id,
                    tag: *tag,
                    elem_kinds,
                });
                for (idx, val) in values.iter().enumerate() {
                    let vr = self.expr(val);
                    let fty = ir_ty(&field_types[idx]);
                    let next = self.reg(ety);
                    self.emit(Inst::EnumSetReg {
                        dst: next,
                        enum_val: cur,
                        field_idx: idx as u32,
                        item: vr,
                        item_ty: fty,
                    });
                    self.release_if_heap(vr, fty);
                    cur = next;
                }
                cur
            }
            TExprKind::RecordFieldGet {
                target,
                field_idx,
                field_ty,
            } => {
                let tr = self.expr(target);
                let fty = ir_ty(field_ty);
                let d = self.reg(fty);
                self.emit(Inst::RecordGet {
                    dst: d,
                    rec: tr,
                    field_idx: *field_idx,
                    field_ty: fty,
                });
                if fty.is_heap() {
                    self.emit(Inst::Retain { ptr: d });
                }
                self.release_if_heap(tr, ir_ty(&target.ty));
                d
            }
            TExprKind::TextIndex { target, index } => {
                let tr = self.expr(target);
                let ir = self.expr(index);
                let d = self.reg(Ty::Str);
                self.emit(Inst::TextIndex {
                    dst: d,
                    text: tr,
                    idx1: ir,
                    line,
                });
                self.release_if_heap(tr, Ty::Str);
                self.emit_check_err();
                d
            }
            TExprKind::TextSlice { text, start, end } => {
                let tr = self.reg(Ty::Str);
                self.emit(Inst::Load {
                    dst: tr,
                    local: Local(text.0),
                });
                let sr = self.expr(start);
                let er = self.expr(end);
                let d = self.reg(Ty::Str);
                self.emit(Inst::TextSlice {
                    dst: d,
                    text: tr,
                    bas1: sr,
                    bit1: er,
                    line,
                });
                self.emit_check_err();
                d
            }
            TExprKind::TextConcat(a, b) => {
                let ra = self.expr(a);
                let rb = self.expr(b);
                let d = self.reg(Ty::Str);
                self.emit(Inst::TextConcat {
                    dst: d,
                    a: ra,
                    b: rb,
                });
                self.release_if_heap(ra, Ty::Str);
                self.release_if_heap(rb, Ty::Str);
                d
            }
            TExprKind::TextContains { container, needle } => {
                let tr = self.reg(Ty::Str);
                self.emit(Inst::Load {
                    dst: tr,
                    local: Local(container.0),
                });
                let nr = self.expr(needle);
                let d = self.reg(Ty::Bool);
                self.emit(Inst::TextContains {
                    dst: d,
                    text: tr,
                    needle: nr,
                });
                self.release_if_heap(nr, Ty::Str);
                d
            }
            TExprKind::TextStartsWith { text, prefix } => {
                let tr = self.expr(text);
                let pr = self.expr(prefix);
                let d = self.reg(Ty::Bool);
                self.emit(Inst::TextStartsWith {
                    dst: d,
                    text: tr,
                    prefix: pr,
                });
                self.release_if_heap(tr, Ty::Str);
                self.release_if_heap(pr, Ty::Str);
                d
            }
            TExprKind::TextEndsWith { text, suffix } => {
                let tr = self.expr(text);
                let sr = self.expr(suffix);
                let d = self.reg(Ty::Bool);
                self.emit(Inst::TextEndsWith {
                    dst: d,
                    text: tr,
                    suffix: sr,
                });
                self.release_if_heap(tr, Ty::Str);
                self.release_if_heap(sr, Ty::Str);
                d
            }
            TExprKind::MonotonicMs => {
                let d = self.reg(Ty::I64);
                self.emit(Inst::MonotonicMs { dst: d });
                d
            }
            TExprKind::EmptyJsonObj => {
                let d = self.reg(Ty::Json);
                self.emit(Inst::JsonEmptyObj { dst: d });
                d
            }
            TExprKind::EmptyJsonArr => {
                let d = self.reg(Ty::Json);
                self.emit(Inst::JsonEmptyArr { dst: d });
                d
            }
            TExprKind::JsonValid(inner) => {
                let r = self.expr(inner);
                let d = self.reg(Ty::Bool);
                self.emit(Inst::JsonValid { dst: d, text: r });
                self.release_if_heap(r, Ty::Str);
                d
            }
            TExprKind::JsonField { target, key } => {
                let tr = self.expr(target);
                let kr = self.expr(key);
                let d = self.reg(Ty::Json);
                self.emit(Inst::JsonField {
                    dst: d,
                    json: tr,
                    key: kr,
                    line,
                });
                self.release_if_heap(tr, Ty::Json);
                self.release_if_heap(kr, Ty::Str);
                self.emit_check_err();
                d
            }
            TExprKind::JsonArrayAt { target, index } => {
                let tr = self.expr(target);
                let ir = self.expr(index);
                let d = self.reg(Ty::Json);
                self.emit(Inst::JsonArrayAt {
                    dst: d,
                    json: tr,
                    idx1: ir,
                    line,
                });
                self.release_if_heap(tr, Ty::Json);
                self.emit_check_err();
                d
            }
            TExprKind::JsonLen(VarId(i)) => {
                let jr = self.reg(Ty::Json);
                self.emit(Inst::Load {
                    dst: jr,
                    local: Local(*i),
                });
                let d = self.reg(Ty::I64);
                self.emit(Inst::JsonLen { dst: d, json: jr });
                d
            }
            TExprKind::JsonContains { container, key } => {
                let jr = self.reg(Ty::Json);
                self.emit(Inst::Load {
                    dst: jr,
                    local: Local(container.0),
                });
                let kr = self.expr(key);
                let d = self.reg(Ty::Bool);
                self.emit(Inst::JsonContains {
                    dst: d,
                    json: jr,
                    key: kr,
                });
                self.release_if_heap(kr, Ty::Str);
                d
            }
            TExprKind::HttpReqBody => {
                let ir = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: ir,
                    local: Local(0),
                });
                let d = self.reg(Ty::Str);
                self.emit(Inst::HttpReqBody { dst: d, istek: ir });
                d
            }
            TExprKind::HttpReqPath => {
                let ir = self.reg(Ty::I64);
                self.emit(Inst::Load {
                    dst: ir,
                    local: Local(0),
                });
                let d = self.reg(Ty::Str);
                self.emit(Inst::HttpReqPath { dst: d, istek: ir });
                d
            }
            TExprKind::GuiReadInput(name) => {
                let nr = self.expr(name);
                let d = self.reg(Ty::Str);
                self.emit(Inst::GuiReadInput { dst: d, name: nr });
                self.release_if_heap(nr, Ty::Str);
                d
            }
            TExprKind::GameKeyDown(key) => {
                let kr = self.expr(key);
                let d = self.reg(Ty::Bool);
                self.emit(Inst::GameKeyDown { dst: d, key: kr });
                self.release_if_heap(kr, Ty::Str);
                d
            }
            TExprKind::GameCollide(a, b) => {
                let aid = self.intern(a);
                let ar = self.reg(Ty::Str);
                self.emit(Inst::ConstStr { dst: ar, id: aid });
                let bid = self.intern(b);
                let br = self.reg(Ty::Str);
                self.emit(Inst::ConstStr { dst: br, id: bid });
                let d = self.reg(Ty::Bool);
                self.emit(Inst::GameCollide {
                    dst: d,
                    a: ar,
                    b: br,
                });
                d
            }
            TExprKind::GameDeltaTime => {
                let d = self.reg(Ty::F64);
                self.emit(Inst::GameDeltaTime { dst: d });
                d
            }
            TExprKind::CaptureGet { index } => {
                let ty = ir_ty(&e.ty);
                let env_loc = self.env_local.expect("kapama ortamı yok");
                let env_r = self.reg(Ty::EnvPtr);
                self.emit(Inst::Load {
                    dst: env_r,
                    local: env_loc,
                });
                let d = self.reg(ty);
                self.emit(Inst::ClosureEnvGet {
                    dst: d,
                    env: env_r,
                    index: *index,
                    ty,
                });
                if ty.is_heap() {
                    self.emit(Inst::Retain { ptr: d });
                }
                d
            }
            TExprKind::Closure { func_idx, captures } => {
                let mut cap_regs = Vec::with_capacity(captures.len());
                let mut cap_kinds = Vec::with_capacity(captures.len());
                let mut cap_tys = Vec::with_capacity(captures.len());
                for c in captures {
                    let cty = ir_ty(&c.ty);
                    let (kind, _) = elem_info(&c.ty);
                    cap_regs.push(self.expr(c));
                    cap_kinds.push(kind);
                    cap_tys.push(cty);
                }
                let d = self.reg(Ty::Func);
                self.emit(Inst::ClosureNew {
                    dst: d,
                    func_idx: *func_idx,
                    capture_kinds: cap_kinds,
                    captures: cap_regs.clone(),
                });
                for (r, ty) in cap_regs.into_iter().zip(cap_tys) {
                    self.release_if_heap(r, ty);
                }
                d
            }
        }
    }

    fn short_circuit(&mut self, e: &TExpr, l: &TExpr, r: &TExpr) -> Reg {
        let is_and = matches!(e.kind, TExprKind::Bin(TBin::And, _, _));
        let tmp = self.local(Ty::Bool);
        let a = self.expr(l);
        self.store_local(tmp, a);
        let rhs_b = self.new_block();
        let join = self.new_block();
        let (then_, else_) = if is_and { (rhs_b, join) } else { (join, rhs_b) };
        self.set_term(Term::Branch {
            cond: a,
            then_: BlockId(then_ as u32),
            else_: BlockId(else_ as u32),
        });
        self.cur = rhs_b;
        let b = self.expr(r);
        self.store_local(tmp, b);
        self.set_term(Term::Jump(BlockId(join as u32)));
        self.cur = join;
        let d = self.reg(Ty::Bool);
        self.emit(Inst::Load { dst: d, local: tmp });
        d
    }
}
