rule IndoXploit_Webshell {
  meta:
    description = "Deteksi IndoXploit PHP webshell"
    author      = "NetWatch WebShield"
    severity    = "critical"
  strings:
    $s1 = "IndoXploit" nocase
    $s2 = "eval(base64_decode" nocase
    $s3 = "system($_GET" nocase
    $s4 = "shell_exec($_POST" nocase
  condition:
    any of them
}

rule PHP_Backdoor_Obfuscated {
  meta:
    description = "Deteksi PHP backdoor dengan obfuscation berlapis"
    severity    = "high"
  strings:
    $chain1 = /eval\s*\(\s*base64_decode\s*\(/
    $chain2 = /eval\s*\(\s*gzinflate\s*\(/
    $chain3 = /eval\s*\(\s*str_rot13\s*\(/
    $shell1 = "shell_exec" nocase
    $shell2 = "passthru" nocase
  condition:
    any of ($chain*) and any of ($shell*)
}

rule Judi_Online_Injection {
  meta:
    description = "Deteksi injeksi konten judi online"
    severity    = "high"
  strings:
    $kw1  = "slot gacor" nocase
    $kw2  = "togel online" nocase
    $kw3  = "scatter hitam" nocase
    $kw4  = "link alternatif" nocase
    $kw5  = "maxwin" nocase
    $hide = /<(iframe|div)[^>]+(display\s*:\s*none|visibility\s*:\s*hidden)/
  condition:
    2 of ($kw*) or $hide
}
