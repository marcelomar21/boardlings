import sys,subprocess,re
A,B="lab/src/scrub.rs","lab/src/scrub/read.rs"
o={f:open(f).read() for f in(A,B)}
def sub(f,a,b):
    assert o[f].count(a)==1,(a,o[f].count(a)); return {f:o[f].replace(a,b)}
a='''            if let Some((from, to)) = value.filter('''
W=[("the search goes on after the value, as before",sub(A,a,'''            at = at.max(value.map_or(at, |v| v.1));\n'''+a)),
 ("one form cuts before the next one looks, as before",sub(A,"    names.iter().filter(there).for_each(|f| f.look(text, &mut found));\n    let found = joined(found);\n    let (mut text, mut n) = (marked(text, &found), found.len());",
  "    let (mut text, mut n) = (text.to_string(), 0);\n    for f in names.iter().filter(there) {\n        found.clear();\n        f.look(&text, &mut found);\n        n += found.len();\n        text = marked(&text, &found);\n    }")),
 ("the second value of a chain is not joined to the first",sub(A,"last.1 = last.1.max(to),","{}")),
 ("no block of YAML",sub(B,"    let t = p.text;\n    let rest = t[from..].strip_prefix(['|', '>'])?","    let t = p.text;\n    let rest = t[from..].strip_prefix(['\\u{1}'])?")),
 ("a doubled quote ends the text",sub(B,"} else if deep == 0 && b.get(i + 1) == Some(&q) {","} else if false {")),
]
for name,files in W:
    for f in o: open(f,"w").write(files.get(f,o[f]))
    r=subprocess.run("cd lab && cargo test scrub 2>&1",shell=True,capture_output=True,text=True).stdout
    print("BREAK",name,"|",re.findall(r"^test (\S+) \.\.\. FAILED",r,re.M),"|",re.findall(r"^\d+ of \d+ stay",r,re.M),"|","COMPILE" if "could not compile" in r else re.findall("test result.*",r)[:1])
for f in o: open(f,"w").write(o[f])
