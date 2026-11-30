p = r"D:\Projects Overflow\City Racing Work\rust\crworld\src\terrain.rs"
s = open(p, encoding="utf-8").read()
i = s.index("#[cfg(test)]")
head, tail = s[:i], s[i:]
n1 = tail.count(", FREE)")
n2 = tail.count(", &|i| g.weight(i))")
tail = tail.replace(", FREE)", ", TOP, FREE).0").replace(", &|i| g.weight(i))", ", TOP, &|i| g.weight(i)).0")
tail = tail.replace("    const FREE: &dyn Fn(usize) -> f32 = &|_| 1.0;", "    const FREE: &dyn Fn(usize) -> f32 = &|_| 1.0;\n    /// far over anything a test makes: the limit itself has its own tests\n    const TOP: f32 = 1000.0;")
open(p, "w", encoding="utf-8", newline="\n").write(head + tail)
print(n1, n2)
