import re, sys, json
src = open(sys.argv[1], encoding='utf-8').read()
def tokens(s):
    i=0; out=[]
    while i < len(s):
        c=s[i]
        if c.isspace(): i+=1; continue
        if s.startswith('//', i): i=s.index('\n', i); continue
        if s.startswith('#"', i):
            j=s.index('"#', i+2); out.append(('s', s[i+2:j])); i=j+2; continue
        if c=='"':
            j=i+1; buf=''
            while s[j]!='"':
                if s[j]=='\\':
                    n=s[j+1]
                    buf+={'n':'\n','t':'\t','"':'"','\\':'\\'}.get(n, '\\'+n); j+=2
                else: buf+=s[j]; j+=1
            out.append(('s', buf)); i=j+1; continue
        m=re.match(r'-?\d+(\.\d+)?', s[i:])
        if m: out.append(('n', float(m.group()))); i+=len(m.group()); continue
        if c in '[]():,': out.append((c,c)); i+=1; continue
        raise Exception('bad char %r at %d: %r'%(c,i,s[i:i+40]))
    return out
def parse(t, k=0):
    kind,v=t[k]
    if kind in 'sn': return v, k+1
    if kind=='(':
        items=[]; k+=1
        while t[k][0]!=')':
            x,k=parse(t,k); items.append(x)
            if t[k][0]==',': k+=1
        return tuple(items), k+1
    if kind=='[':
        k+=1
        if t[k][0]==':' : return {}, k+2
        items=[]; isdict=None
        while t[k][0]!=']':
            x,k=parse(t,k)
            if t[k][0]==':':
                y,k=parse(t,k+1); items.append((x,y)); isdict=True
            else: items.append(x)
            if t[k][0]==',': k+=1
        return (dict(items) if isdict else items), k+1
    raise Exception(t[k])
vals={}
for m in re.finditer(r'static let (\w+): [^=]+= ', src):
    name=m.group(1); start=m.end()
    t=tokens_from=None
    # find matching end by parsing tokens progressively
    depth=0; i=start
    # crude: scan to balanced end
    in_raw=False; in_str=False
    while True:
        c=src[i]
        if src.startswith('#"',i) and not in_str: j=src.index('"#',i+2); i=j+2; continue
        if c=='"':
            j=i+1
            while src[j]!='"':
                j+= 2 if src[j]=='\\' else 1
            i=j+1; continue
        if c in '[(': depth+=1
        if c in '])': depth-=1
        i+=1
        if depth==0: break
    vals[name]=parse(tokens(src[start:i]))[0]
def rs(s): 
    h='#'*3
    return 'r%s"%s"%s'%(h,s,h)
def f(x): return repr(float(x))
o=['//! Generated from Sugerly/App/ModerationLexicon.swift (same lists as the',
   '//! website). Regenerate: python3 tools/genlex.py ../Sugerly/App/ModerationLexicon.swift > src/lexicon.rs',
   '#![allow(clippy::all)]','']
def wmap(name, d):
    o.append('pub const %s: &[(&str, &[(&str, f64)])] = &['%name.upper())
    for cat in sorted(d):
        o.append('    (%s, &[%s]),'%(rs(cat), ', '.join('(%s, %s)'%(rs(w),f(v)) for w,v in d[cat].items())))
    o.append('];')
wmap('terms', vals['terms']); wmap('phrases', vals['phrases'])
o.append('pub const PATTERNS: &[(&str, &[(&str, f64)])] = &[')
for cat in sorted(vals['patterns']):
    o.append('    (%s, &[%s]),'%(rs(cat), ', '.join('(%s, %s)'%(rs(p),f(w)) for p,w in vals['patterns'][cat])))
o.append('];')
for name in ['compact','allow','secondPerson','safeDomains','shorteners','invites']:
    rn=re.sub(r'([A-Z])', r'_\1', name).upper()
    o.append('pub const %s: &[&str] = &[%s];'%(rn, ', '.join(rs(w) for w in vals[name])))
o.append('pub const REASONS: &[(&str, &str)] = &[')
for k,v in vals['reasons'].items(): o.append('    (%s, %s),'%(rs(k), rs(v)))
o.append('];')
print('\n'.join(o))
print('counts', {k:(len(v) if hasattr(v,'__len__') else v) for k,v in vals.items()}, file=sys.stderr)
