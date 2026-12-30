"""Each break changes one thing on purpose. The tests have to notice."""
import subprocess, sys
B = {
 "base15": ("", []), "base18": ("", []),
 "second-look": ("src/http.rs", [("    let mut own = None;\n    if asks {\n        match admit(&a, &m, req.uri(), h) {", "    let mut own = None;\n    let early = admit(&a, &m, req.uri(), h);\n    if asks {\n        match admit(&a, &m, req.uri(), h) {"), ("        match admit(&a, &m, &parts.uri, &parts.headers) {", "        match early {")]),
 "in-transaction": ("src/people.rs", [("            by.may(&t)?;\n", "")] ),
 "restore-strip": ("src/backup.rs", [("        strip(&new).map_err(why(\"Could not take the sessions out of the copy\"))?;\n", "")]),
 "half": ("src/backup.rs", [("    data.join(paths::NEW_DATABASE).exists() && empty(", "    false && empty(")]),
 "places": ("src/http.rs", [("const OF_ONE: usize = 8;", "const OF_ONE: usize = 64;")]),
 "host-cookie": ("src/http.rs", [("const HOST_COOKIE: &str = \"__Host-boardlings_session\";", "const HOST_COOKIE: &str = \"boardlings_session\";")]),
 "invisible": ("src/people.rs", [("!c.is_ascii() && c.is_alphanumeric() &&", "!c.is_ascii() &&")]),
 "people-404": ("src/http.rs", [("if people && a.signin.is_none() {", "if false && people && a.signin.is_none() {")]),
 "first-account": ("src/people.rs", [("|r| r.get::<_, String>(0))? != account {", "|r| r.get::<_, String>(0))? == \"never\" {")]),
 "new-route": ("src/http.rs", [("        .route(\"/api/demo\", post(demo))", "        .route(\"/api/demo\", post(demo))\n        .route(\"/api/extra\", get(board))")]),
 "agent-may-people": ("src/http.rs", [("&& (people || path.starts_with(\"/api/t3\")", "&& (path.starts_with(\"/api/t3\")")]),
 "id-leaves": ("src/http.rs", [("        self.sign(&mut b, sees)?;\n        self.tell_who(&mut b, sees);\n        Ok(b)\n    }\n    /// One card", "        self.tell_who(&mut b, sees);\n        Ok(b)\n    }\n    /// One card")]),
 "line-unsigned": ("src/http.rs", [("if app.sign(&mut v, &who).is_err() {", "if false && app.sign(&mut v, &who).is_err() {")]),
 "version-ignored": ("src/store.rs", [("a.changed.filter(|_| a.version == c.version)", "a.changed")]),
 "said-without-accounts": ("src/http.rs", [("if self.signin.is_none() {\n                    card.remove(field);", "if false {\n                    card.remove(field);")]),
 "hidden-in-name": ("src/people.rs", [(".filter(|c| !hidden(*c)).collect();", ".filter(|c| !hidden(*c) || true).collect();")]),
 "name-forgotten": ("src/people.rs", [("UPDATE people_names SET email=NULL WHERE email=?1", "DELETE FROM people_names WHERE email=?1")]),
 "same-person-back": ("src/people.rs", [("UPDATE people_names SET email=NULL WHERE email=?1", "UPDATE people_names SET email=email WHERE email=?1")]),
 "no-limit": ("src/people.rs", [("const NAME: usize = 60;", "const NAME: usize = 60000;")]),
}
ok = True
for name in sys.argv[1:]:
    subprocess.run(["git", "checkout", "-q", "--", "src"], check=True)
    file, edits = B[name]
    if file:
        s = open(file).read()
        for a, b in edits:
            assert a in s, (name, a)
            s = s.replace(a, b)
        open(file, "w").write(s)
    r = subprocess.run(["cargo", "test", "--locked", "--no-fail-fast", "--lib", "--test", "people", "--test", "signin", "--test", "cli"], capture_output=True, text=True)
    out = r.stdout + r.stderr
    failed = sorted({l.split()[1] for l in out.splitlines() if l.startswith("test ") and l.rstrip().endswith("FAILED")})
    if "error: could not compile" in out: failed = ["DOES NOT COMPILE " + next((l for l in out.splitlines() if l.startswith("error")), "")]
    print(f"RESULT {name}: {'caught by ' + ', '.join(failed) if failed else 'NOTHING FAILED'} (exit {r.returncode})", flush=True)
subprocess.run(["git", "checkout", "-q", "--", "src"], check=True)
