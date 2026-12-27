"""Export two pinned source trees with the same test-only scheduler probe."""
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]
BEFORE, AFTER = "5b6f76f", "471b5ac"


def git(*args):
    return subprocess.check_output(["git", *args], cwd=ROOT)


def prepare(destination, revision):
    target = destination / revision
    target.mkdir()
    archive = git("archive", revision, "backend", "agent", "Cargo.toml", "Cargo.lock")
    subprocess.run(["tar", "-xf", "-", "-C", target], input=archive, check=True)
    src = target / "backend/src"
    network = src / "network.rs"
    fixture = (HERE / "comparison.rs").read_text()
    if revision == BEFORE:
        # Only the TLS test helper changed here. Do not backport the scheduler.
        network.write_bytes(git("show", "a04ddfd:backend/src/network.rs"))
        fixture = fixture.replace("                    session_id: None,\n", "")
    code = network.read_text()
    start = code.index("tokio::time::sleep(delay).await;", code.index("if let Some(delay) = baseline_delay"))
    code = code[:start] + """tokio::time::sleep(if super::P1_RECOVER.load(std::sync::atomic::Ordering::SeqCst) {
                                Duration::from_millis(10)
                            } else { delay }).await;""" + code[start + len("tokio::time::sleep(delay).await;"):]
    network.write_text(code + """
#[cfg(test)]
pub(crate) static P1_RECOVER: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
""")
    (src / "p1check.rs").write_text(fixture)
    with (src / "monitoring.rs").open("a") as file:
        file.write('\n#[cfg(test)]\n#[path = "p1check.rs"]\nmod p1check;\n')


if __name__ == "__main__":
    output = Path(sys.argv[1]).resolve()
    output.mkdir(parents=True, exist_ok=False)
    for version in (BEFORE, AFTER):
        prepare(output, version)
