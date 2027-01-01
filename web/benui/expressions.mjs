// Execute the BenUI scene's expression tables. No eval, generated source,
// or application-specific parsing is used by this browser target.
export class Completion {
  constructor(kind, value) { this.kind = kind; this.value = value; }
}

export class Scope {
  constructor(parent = null, object = null, names = {}) {
    this.parent = parent; this.object = object; this.names = names;
  }
  owner(name) {
    if (Object.hasOwn(this.names, name)) return this.names;
    if (this.object && name in this.object) return this.object;
    if (this.parent) return this.parent.owner(name);
    return null;
  }
  get(name) { const owner = this.owner(name); return owner?.[name]; }
  set(name, value) {
    const owner = this.owner(name);
    if (!owner) throw new ReferenceError(`Unknown BenUI name: ${name}`);
    owner[name] = value;
    return value;
  }
}

const binary = {
  '+': (a,b) => a+b, '-': (a,b) => a-b, '*': (a,b) => a*b,
  '/': (a,b) => a/b, '%': (a,b) => a%b, '**': (a,b) => a**b,
  '==': (a,b) => a==b, '!=': (a,b) => a!=b,
  '===': (a,b) => a===b, '!==': (a,b) => a!==b,
  '<': (a,b) => a<b, '<=': (a,b) => a<=b, '>': (a,b) => a>b, '>=': (a,b) => a>=b,
  '&': (a,b) => a&b, '|': (a,b) => a|b, '^': (a,b) => a^b,
  '<<': (a,b) => a<<b, '>>': (a,b) => a>>b, '>>>': (a,b) => a>>>b,
  'in': (a,b) => a in b, 'instanceof': (a,b) => a instanceof b,
};

export class Interpreter {
  constructor(ast) { this.ast = ast; }
  reference(id, scope) {
    const e = this.ast.exprs[id];
    if (e.kind === 'ident') return { get: () => scope.get(e.sval), set: v => scope.set(e.sval,v) };
    if (e.kind === 'member' || e.kind === 'index') {
      const object = this.expr(e.a,scope);
      const key = e.kind === 'member' ? e.sval : this.expr(e.b,scope);
      return { object, key, get: () => object[key], set: v => (object[key] = v), del: () => delete object[key] };
    }
    throw new SyntaxError(`Invalid BenUI assignment target: ${e.kind}`);
  }
  args(ids, scope) {
    const out = [];
    for (const id of ids) {
      const e = this.ast.exprs[id];
      if (e.kind === 'spread') out.push(...this.expr(e.a,scope));
      else out.push(this.expr(id,scope));
    }
    return out;
  }
  pattern(id, value, scope, declare = true) {
    if (id < 0) return;
    const p = this.ast.pats[id];
    if (value === undefined && p.dflt >= 0) value = this.expr(p.dflt,scope);
    if (p.kind === 'ident' || p.kind === 'rest') {
      if (declare) scope.names[p.name] = value;
      else scope.set(p.name,value);
    } else if (p.kind === 'array') {
      let i = 0;
      for (const child of p.elems) {
        const rest = this.ast.pats[child].kind === 'rest';
        this.pattern(child,rest ? Array.from(value ?? []).slice(i) : value?.[i],scope,declare);
        i++;
      }
    } else if (p.kind === 'object') {
      const used = new Set();
      p.elems.forEach((child,i) => {
        const key = p.keys[i];
        const rest = this.ast.pats[child].kind === 'rest';
        this.pattern(child,rest ? Object.fromEntries(Object.entries(value ?? {}).filter(([k]) => !used.has(k))) : value?.[key],scope,declare);
        used.add(key);
      });
    } else throw new SyntaxError(`Unsupported JS pattern: ${p.kind}`);
  }
  fn(params, stmts, expr, closure, arrow = false) {
    const vm = this;
    return function(...args) {
      const local = new Scope(closure, null, {arguments:args});
      if (!arrow) local.names.this = this;
      params.forEach((id,i) => vm.pattern(id,vm.ast.pats[id].kind === 'rest' ? args.slice(i) : args[i],local));
      try {
        if (expr >= 0) return vm.expr(expr,local);
        vm.block(stmts,local);
      } catch (e) {
        if (e instanceof Completion && e.kind === 'return') return e.value;
        throw e;
      }
    };
  }
  expr(id, scope) {
    if (id < 0) return undefined;
    const e = this.ast.exprs[id];
    const ev = i => this.expr(i,scope);
    switch (e.kind) {
      case 'num': return Number(e.sval);
      case 'str': return e.sval;
      case 'bool': return e.flag;
      case 'null': return null;
      case 'undef': return undefined;
      case 'this': {
        for(let context=scope;context;context=context.parent){if(Object.hasOwn(context.names,'this'))return context.names.this;if(context.object)return context.object;}
        return undefined;
      }
      case 'ident': return scope.get(e.sval);
      case 'regex': return new RegExp(e.sval,e.op);
      case 'template': return e.children.map(i => String(ev(i))).join('');
      case 'array': return this.args(e.children,scope);
      case 'object': {
        const object = {};
        e.children.forEach((id,i) => {
          if (e.key_exprs[i] === -2) Object.assign(object,ev(id));
          else object[e.key_exprs[i] < 0 ? e.keys[i] : ev(e.key_exprs[i])] = ev(id);
        });
        return object;
      }
      case 'member': case 'index': {
        const object = ev(e.a);
        if (e.flag && object == null) return undefined;
        if (object == null) throw new TypeError(`Cannot read ${e.sval || 'index'} of ${object}`);
        const key = e.kind === 'member' ? e.sval : ev(e.b);
        if (typeof object === 'string' && key === 'arg') return (...args) => formatArgs(object,args);
        return object[key];
      }
      case 'arrow': case 'func': return this.fn(e.params,e.stmts,e.a,scope,e.kind === 'arrow');
      case 'call': {
        const callee = this.ast.exprs[e.a];
        let fn, receiver;
        if (callee.kind === 'member' || callee.kind === 'index') {
          receiver = ev(callee.a);
          if ((callee.flag || e.flag) && receiver == null) return undefined;
          const key=callee.kind === 'member' ? callee.sval : ev(callee.b);
          fn = typeof receiver === 'string' && key === 'arg' ? (...args)=>formatArgs(receiver,args) : receiver?.[key];
        } else { fn = ev(e.a); receiver = scope.object; }
        if (e.flag && fn == null) return undefined;
        if (typeof fn !== 'function') throw new TypeError(`BenUI call is not a function: ${callee.sval || callee.kind}`);
        return Reflect.apply(fn,receiver,this.args(e.children,scope));
      }
      case 'new': return Reflect.construct(ev(e.a),this.args(e.children,scope));
      case 'unary': {
        if (e.op === 'delete') return this.reference(e.a,scope).del?.() ?? true;
        const a = ev(e.a);
        switch (e.op) {
          case '!': return !a; case '~': return ~a; case '+': return +a;
          case '-': return -a; case 'typeof': return typeof a; case 'void': return undefined;
        }
        break;
      }
      case 'update': {
        const ref = this.reference(e.a,scope), old = Number(ref.get());
        const value = ref.set(old + (e.op === '++' ? 1 : -1));
        return e.flag ? value : old;
      }
      case 'binary': {
        const a = ev(e.a);
        if (e.op === '&&') return a && ev(e.b);
        if (e.op === '||') return a || ev(e.b);
        if (e.op === '??') return a ?? ev(e.b);
        return binary[e.op](a,ev(e.b));
      }
      case 'assign': {
        const ref = this.reference(e.a,scope);
        if (e.op === '=') return ref.set(ev(e.b));
        const a = ref.get();
        if (e.op === '&&=') return a ? ref.set(ev(e.b)) : a;
        if (e.op === '||=') return a ? a : ref.set(ev(e.b));
        if (e.op === '??=') return a == null ? ref.set(ev(e.b)) : a;
        return ref.set(binary[e.op.slice(0,-1)](a,ev(e.b)));
      }
      case 'ternary': return ev(e.a) ? ev(e.b) : ev(e.c);
      case 'comma': { let value; for (const id of e.children) value = ev(id); return value; }
      case 'block_expr': {
        try { return this.block(e.stmts,new Scope(scope)); }
        catch (c) { if (c instanceof Completion && c.kind === 'return') return c.value; throw c; }
      }
    }
    throw new SyntaxError(`Unsupported BenUI expression: ${e.kind} ${e.op}`);
  }
  block(ids, scope) {
    // Function declarations are hoisted within their lexical block.
    for (const id of ids) {
      const s = this.ast.stmts[id];
      if (s.kind === 'func') scope.names[s.sval] = this.fn(s.params,s.stmts,-1,scope);
    }
    let value;
    for (const id of ids) value = this.stmt(id,scope);
    return value;
  }
  stmt(id, scope) {
    if (id < 0) return;
    const s = this.ast.stmts[id], ev = i => this.expr(i,scope);
    const loop = body => {
      try { body(); return true; }
      catch (c) {
        if (!(c instanceof Completion)) throw c;
        if (c.kind === 'break') return false;
        if (c.kind === 'continue') return true;
        throw c;
      }
    };
    switch (s.kind) {
      case 'empty': case 'func': return;
      case 'expr': return ev(s.e1);
      case 'block': return this.block(s.stmts,new Scope(scope));
      case 'var': s.pats.forEach((p,i) => this.pattern(p,ev(s.inits[i]),scope)); return;
      case 'if': return this.stmt(ev(s.e1) ? s.s1 : s.s2,scope);
      case 'return': throw new Completion('return',ev(s.e1));
      case 'break': case 'continue': throw new Completion(s.kind);
      case 'throw': throw ev(s.e1);
      case 'while': while (ev(s.e1)) { if (!loop(() => this.stmt(s.s1,scope))) break; } return;
      case 'do_while': do { if (!loop(() => this.stmt(s.s1,scope))) break; } while (ev(s.e1)); return;
      case 'for': {
        const local = new Scope(scope);
        this.stmt(s.s1,local);
        while (s.e1 < 0 || this.expr(s.e1,local)) {
          if (!loop(() => this.stmt(s.s2,local))) break;
          this.expr(s.e2,local);
        }
        return;
      }
      case 'for_of': case 'for_in': {
        const value = ev(s.e1);
        for (const item of s.kind === 'for_of' ? value : Object.keys(value)) {
          const local = new Scope(scope);
          if (s.pat >= 0) this.pattern(s.pat,item,local);
          else this.reference(s.e2,local).set(item);
          if (!loop(() => this.stmt(s.s1,local))) break;
        }
        return;
      }
      case 'try': {
        try { return this.stmt(s.s1,scope); }
        catch (e) {
          if (e instanceof Completion || s.s2 < 0) throw e;
          return this.stmt(s.s2,new Scope(scope,null,{[s.sval]:e}));
        } finally { this.stmt(s.s3,scope); }
      }
      case 'switch': {
        const value = ev(s.e1);
        let first = s.cases.findIndex(c => c.expr >= 0 && ev(c.expr) === value);
        if (first < 0) first = s.cases.findIndex(c => c.expr < 0);
        if (first < 0) return;
        try { for (const c of s.cases.slice(first)) this.block(c.stmts,scope); }
        catch (c) { if (!(c instanceof Completion && c.kind === 'break')) throw c; }
        return;
      }
    }
    throw new SyntaxError(`Unsupported BenUI statement: ${s.kind}`);
  }
}

function formatArgs(text,args) {
  for (const arg of args) {
    const matches=[...text.matchAll(/%([1-9][0-9]?)/g)].map(m=>Number(m[1]));
    if(!matches.length)break;
    const minimum=Math.min(...matches);
    text=text.replace(new RegExp(`%${minimum}(?![0-9])`,'g'),String(arg));
  }
  return text;
}
