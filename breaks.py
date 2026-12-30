import subprocess,re
A,B="lab/src/scrub.rs","lab/src/scrub/read.rs"
o={f:open(f).read() for f in(A,B)}
def sub(f,a,b):
    assert o[f].count(a)==1,(a,o[f].count(a)); return {f:o[f].replace(a,b)}
def drop(start):
    l=[x for x in o[A].split("\n") if x.strip().startswith(start)]; assert len(l)==1,(start,len(l)); return {A:o[A].replace(l[0]+"\n","")}
W=[("1 no value between tags",drop('after("password", &["name", "key"]')),
 ("2 no fields of PHP",drop('after("password", &["protected]"')),
 ("3 no cookies in lines",sub(B,".or_else(object).or_else(list)",".or_else(object)")),
 ("4 no PASSWORD of SQL",drop('after("password", &["password"], r"\\bPASSWORD')),
 ("5 no Key ()=()",drop('after("password", &[")=("]')),
 ("6 colors stay",sub(A,"visible(&uncolored(text))","visible(text)")),
 ("7 code after a token goes, as before",sub(B,'b"expected token"','b"expected-token"')),
 ("8 a tag with no end takes what is after it",sub(B,"p.line(start))).filter(|_| !rest.starts_with(' '))","p.text.len()))")),
 ("9 words of a page go",sub(B,'["a", "button", "form", "input", "label", "meta", "select"]','["-"]')),
]
for name,files in W:
    for f in o: open(f,"w").write(files.get(f,o[f]))
    r=subprocess.run("cd lab && cargo test scrub 2>&1",shell=True,capture_output=True,text=True).stdout
    print("BREAK",name,"|",re.findall(r"^test (\S+) \.\.\. FAILED",r,re.M),"|",re.findall(r"\d+ of \d+ stay",r),"|","COMPILE" if "could not compile" in r else re.findall("test result.*",r)[:1],flush=True)
for f in o: open(f,"w").write(o[f])
