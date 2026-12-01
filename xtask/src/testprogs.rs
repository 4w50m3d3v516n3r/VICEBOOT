//! VICE testprogs accuracy check (Phase 9, ADR 0018): a subset of VICE's own
//! emulation test programs, run by the same x64sc binary on Linux (the
//! reference) and on VICEBOOT (`kernel/tests/testprogs.rs`); every exit code
//! must match.
//!
//! The programs come from VICE's `testprogs` repository at a pinned SVN
//! revision, each checked against its SHA-256. The repository has no licence
//! statement, so they are fetched into the cache for testing only: never
//! committed, never in a published image (docs/resources.md).
//!
//! The subset and its cycle limits/options are taken from VICE's own
//! `testbench/x64sc-testlist.txt` at the same revision (exitcode tests only;
//! `cpu_timing_ntsc` is left out, VICE marks it "not 100% stable").

use std::path::{Path, PathBuf};
use std::process::Command;

use crate::util::{R, cache, mkdirs, output, run};

pub const REVISION: u32 = 46462;

/// One test: directory and program in testprogs, cycle limit, testbench options.
pub struct T {
    pub dir: &'static str,
    pub prg: &'static str,
    pub limit: u64,
    pub opts: &'static str,
    pub sha256: &'static str,
}

pub const TESTS: &[T] = &[
    T { dir: "CPU/64doc", prg: "dadc.prg", limit: 29000000, opts: "", sha256: "7de61ad6afdf6c005d7532e4e89336ede3d4e17a61746dc383a9649561290cbd" },
    T { dir: "CPU/64doc", prg: "dincsbc-deccmp.prg", limit: 26000000, opts: "", sha256: "785ce74dc68bf021303b80a6789d5bacf1e23f943e685248b682abccbc2b2bd6" },
    T { dir: "CPU/64doc", prg: "dincsbc.prg", limit: 26000000, opts: "", sha256: "9039c14b2d096df96091d441a75dab6ba8ac7e3bd9ba5f6284785b4cd5218436" },
    T { dir: "CPU/64doc", prg: "droradc.prg", limit: 30000000, opts: "", sha256: "55e80c0c6c808451ef76d9ad253a75b57359cc0195b8942d94d5b5458e6e7817" },
    T { dir: "CPU/64doc", prg: "dsbc-cmp-flags.prg", limit: 22000000, opts: "", sha256: "27c0a79dc20db24e2cc16a882e31c1e4ace8f1441ec725cd782f488f5b84db80" },
    T { dir: "CPU/64doc", prg: "dsbc.prg", limit: 26000000, opts: "", sha256: "155612010d26776ad8971a159abef7466a61817e89070a9a832350fcfbc15b5d" },
    T { dir: "CPU/64doc", prg: "sbx-c100.prg", limit: 14000000, opts: "", sha256: "373798b0d9437d1845cf98338dc2fdab6412e52c7fd1b63a8c6d3b90001512ce" },
    T { dir: "CPU/Acid800", prg: "cpu_decimal.prg", limit: 22000000, opts: "", sha256: "dca2f8a68a701890f796843ffb33c085017fa211848ea579d4589cfccfdbbf71" },
    T { dir: "CPU/Acid800", prg: "cpu_flags.prg", limit: 22000000, opts: "", sha256: "e17eb91a3f64ce74f754505d7a202def07c0b7bbfad8753caeeb24d2fc6f59e4" },
    T { dir: "CPU/Acid800", prg: "cpu_illegal.prg", limit: 41000000, opts: "", sha256: "090d328a3e8af25fc755e68cb9b9a626b8c926e38980610430826eb3aa471b43" },
    T { dir: "CPU/Acid800", prg: "cpu_insn.prg", limit: 35000000, opts: "", sha256: "68c07c0ca83ddfc6d105ee9e3fb7d3bea8220608b880ae6be21b3e9b8938e91f" },
    T { dir: "CPU/Acid800", prg: "cpu_timing.prg", limit: 22000000, opts: "vicii-pal", sha256: "8ca0b11373a4d24c4266ccbe299a66b198c7fbe270cb6a63c1a832b62e453e11" },
    T { dir: "CPU/Acid800", prg: "cpu_bugs.prg", limit: 25000000, opts: "", sha256: "d964c2ebd1a60811a888b8c87f4e8335936f87a092921a5e072a9ce77dc7797e" },
    T { dir: "CPU/Acid800", prg: "cpu_clisei.prg", limit: 23000000, opts: "", sha256: "3c961ff46cdb733db7d302f7236caf03847c58f82d056bb887bc2383a66167ff" },
    T { dir: "CPU/asap", prg: "cpu_ane.prg", limit: 18000000, opts: "", sha256: "f2469283536d9454a43b9044e7f7969cf1cdf16b20de0a8465fa1e3943ac254b" },
    T { dir: "CPU/asap", prg: "cpu_anx.prg", limit: 18000000, opts: "", sha256: "2cd836560be47ee554c912781b35dd9318ef9b4780450c35dbcc83359eeb75ec" },
    T { dir: "CPU/asap", prg: "cpu_decimal.prg", limit: 160000000, opts: "", sha256: "77255f4ddb9a62861f92ece14e1745742f8206a636e021b4029e035265e6ae4e" },
    T { dir: "CPU/asap", prg: "cpu_las.prg", limit: 10000000, opts: "", sha256: "340033db84e6611c33a974e4e211cda73e736e3f4312cdf1fa8fca0ea0f59aae" },
    T { dir: "CPU/asap", prg: "cpu_shx.prg", limit: 40000000, opts: "", sha256: "7176d1fed67effedebf50ac3c6d1a96ddf11c4916bc010e3191121aa539ef319" },
    T { dir: "CIA/ciavarious", prg: "cia1.prg", limit: 10000000, opts: "", sha256: "4c089a5401c354d7cc468b55b8c33b9e619499046196d9653ce074845112cbf2" },
    T { dir: "CIA/ciavarious", prg: "cia2.prg", limit: 20000000, opts: "", sha256: "a562e6ae711dc965dbf2b080e1ca711a656e55589391c7adeb1dc545033bbd18" },
    T { dir: "CIA/ciavarious", prg: "cia3.prg", limit: 10000000, opts: "cia-old", sha256: "df76bf9fb2d7de971ec7e96a80cafd5009e0c2c15f50506ed3b9f4ef827b9421" },
    T { dir: "CIA/ciavarious", prg: "cia3a.prg", limit: 10000000, opts: "cia-old", sha256: "a9261e419ac00eb84b876226c710cdd75487c9b0c80530a1f62c67e2c9f060fd" },
    T { dir: "CIA/ciavarious", prg: "cia4.prg", limit: 20000000, opts: "cia-old", sha256: "5fa27a64eb96f0d096c83c3623aa6cced693d87fa10627a3ffd021abf1ce6fd2" },
    T { dir: "CIA/ciavarious", prg: "cia5.prg", limit: 20000000, opts: "", sha256: "ca0caca488102a9d8924d84368c07dcb7484a7f88f9587a9cb523aebce85a2dc" },
    T { dir: "CIA/ciavarious", prg: "cia6.prg", limit: 20000000, opts: "", sha256: "5377bbc94816f77d6f220bcfb982efa8f676ca08d241a8ab08bba2cbe6d3aa12" },
    T { dir: "CIA/ciavarious", prg: "cia7.prg", limit: 10000000, opts: "", sha256: "9b9c13eb342cd36a352b7e8f0fb02fe58f45989280eedec228471e5eac589d0b" },
    T { dir: "CIA/ciavarious", prg: "cia8.prg", limit: 10000000, opts: "cia-old", sha256: "aa9a3d19ade7b6339c095b505bc45516f29c95d6c1e4c12233fc4b56f3a70f46" },
    T { dir: "CIA/ciavarious", prg: "cia9.prg", limit: 10000000, opts: "", sha256: "94a5dce2ff930feb99b55835f2465917c009729ef61f4d1067423bfcfb99ec35" },
    T { dir: "CIA/ciavarious", prg: "cia10.prg", limit: 10000000, opts: "", sha256: "9868264550b30f218b26177257626918f01f1c6ff960464b2415ec47c1869ec4" },
    T { dir: "CIA/ciavarious", prg: "cia11.prg", limit: 10000000, opts: "", sha256: "42c68ef67b65c52278aefa0857198fc43fb22b056c051d6ca5b1c8a7c5cd2223" },
    T { dir: "CIA/ciavarious", prg: "cia12.prg", limit: 10000000, opts: "", sha256: "29e93c48b5d79a8cd432601ddbf010b18474761337c7c73fc5171e24d6f05bdf" },
    T { dir: "CIA/ciavarious", prg: "cia13.prg", limit: 10000000, opts: "", sha256: "8834f391a00fff68b9fd342324aeba06281afd189b8b3f59694a9f22ef789984" },
    T { dir: "CIA/ciavarious", prg: "cia14.prg", limit: 10000000, opts: "", sha256: "459c572d0a8981d9de35e51d3f96f7ce4f33716ec8458661424e3ebede263c53" },
    T { dir: "CIA/ciavarious", prg: "cia15.prg", limit: 160000000, opts: "", sha256: "528835bd73e3ef66e06ff5316c561bcfa0b181348b70cc0880f5c4132b4da290" },
    T { dir: "CIA/ciavarious", prg: "cia3new.prg", limit: 10000000, opts: "cia-new", sha256: "1eddb6891179752c79c053df9e267f62572e871a26e1a793106acdacd92ee31d" },
    T { dir: "CIA/ciavarious", prg: "cia3anew.prg", limit: 10000000, opts: "cia-new", sha256: "00a1750a06664de583bd1d6ed93fad7822e31a945635a4dc6cd28f8838d74e14" },
    T { dir: "CIA/ciavarious", prg: "cia4new.prg", limit: 20000000, opts: "cia-new", sha256: "650be635a50c744a01c0f36e0c1f0f713ed982534aba89b1bce81c1e1ef19209" },
    T { dir: "CIA/ciavarious", prg: "cia8new.prg", limit: 10000000, opts: "cia-new", sha256: "1b808978baef016a4ba2d705815f5e32565f6fd96f99885ab6df0d6dd7114065" },
    T { dir: "CIA/irqdelay", prg: "irqdelay.prg", limit: 7000000, opts: "cia-old", sha256: "451c29edbf95e235aba4c6fd36fd0f3a4b13bce48edfec02acc2c0786f21ad74" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-new.prg", limit: 7000000, opts: "cia-new", sha256: "584fbfb8151ef84d023d782128a0e00439a91f8caf3f92f1b1bfebecb0a1bc9e" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-oneshot.prg", limit: 7000000, opts: "cia-old", sha256: "bbc43838be44e11b00740a8e15ad724edeb32a2be170d26d3ba3196399d8965a" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-oneshot-new.prg", limit: 7000000, opts: "cia-new", sha256: "645665750351219949a2c41dc39463714ea997f96e49a2383a1d5321390cbd46" },
    T { dir: "CIA/irqdelay", prg: "irqdelay2.prg", limit: 9000000, opts: "cia-old", sha256: "97f3b99882d8bab2a5324547201cecb99d9f3134474ebe0677bc2c53f7d6ae28" },
    T { dir: "CIA/irqdelay", prg: "irqdelay2-new.prg", limit: 9000000, opts: "cia-new", sha256: "60404cb7df546363b8382a1da40a481a7c31ccfdc72cc8b55c312b2e4b2c0749" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia1-4-new.prg", limit: 10000000, opts: "cia-new", sha256: "0172820c91eee66b3dc71f3ecfe177461d34be565c06007cc0b991fe6502f1e8" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia1-4-old.prg", limit: 10000000, opts: "cia-old", sha256: "66550179230de22f0ad78b38b89bbece8c6d46da5a5d59844d17424db80c4c3b" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia1-oneshot-4-new.prg", limit: 10000000, opts: "cia-new", sha256: "8dbe5dd182eac6068a6133521b387a9a9127ea576a0bdd369d90261185283894" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia1-oneshot-4-old.prg", limit: 10000000, opts: "cia-old", sha256: "eb3770951f22ac58c00a3ff5435db0d65cf6ef14ed86062b5bc0228829a40b16" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia1-oneshot.prg", limit: 10000000, opts: "", sha256: "ad131af292364752aa28cee99f5321b7a142c99c5f7f54173182c8d06cd56632" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia1.prg", limit: 10000000, opts: "", sha256: "221e0e4b6dacc918688a9142006b26200b1ee9df848f6300661b75ae7f184fce" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia2-4.prg", limit: 10000000, opts: "", sha256: "98ff6c6dece60a2ae31d9971bacd5233b1253420b99b238f698631c00f90a260" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia2-oneshot-4.prg", limit: 10000000, opts: "", sha256: "abf6bc692d8e5155631f6ebf8e9a208bcf48b7a9bba9d21f126d64f2ad1b058a" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia2-oneshot.prg", limit: 10000000, opts: "", sha256: "32f0453760cb86a24b7505832a345503d3ea3eec9ca8d94ca8a17ad825d76d36" },
    T { dir: "CIA/irqdelay", prg: "irqdelay-cia2.prg", limit: 10000000, opts: "", sha256: "379a28e6d2528801e88bec7952a5fb34660ae90807b2ddae983d92d205b6e48a" },
    T { dir: "VICII/spritecollisions", prg: "sprite-gfx-collision-cycle.prg", limit: 10000000, opts: "vicii-pal", sha256: "43658351dd8bff454d3b40e58345ff7bc56f9be2b39d8a41980a6c629dc548df" },
    T { dir: "VICII/spritecollisions", prg: "sprite-sprite-collision-cycle.prg", limit: 10000000, opts: "vicii-pal", sha256: "7c4c02eb0a6e660c091851c7359fa98b58ddcd8db2a738c5028601e01eead885" },
    T { dir: "VICII/spritecollisions", prg: "sprite-sprite.prg", limit: 10000000, opts: "vicii-pal", sha256: "66ecf9250345fa1b99da8660ca208a7a8627c7e72d49bb6b0fc9282df059f1a4" },
    T { dir: "VICII/spritecollisions", prg: "sprite-sprite-hi-hi.prg", limit: 10000000, opts: "", sha256: "984e2c59d4c96f523d5370279d25836e357512cd0802c9ad3eae5c92dc6e61fe" },
    T { dir: "VICII/spritecollisions", prg: "sprite-sprite-mc-hi.prg", limit: 10000000, opts: "", sha256: "ab19b836b3a4791e3fcf7a1a942eb480d586266bb0f602b4aec93b0bf68ae4bd" },
    T { dir: "VICII/spritecollisions", prg: "sprite-sprite-hi-mc.prg", limit: 10000000, opts: "", sha256: "0167feb79a138465d370474770a211b37ab97cd567e7a06cae7770a512be18a9" },
    T { dir: "VICII/spritecollisions", prg: "sprite-sprite-mc-mc.prg", limit: 10000000, opts: "", sha256: "1cb620a077c9f56b64346e2e43f71fe2ffebbe6f2dcfcca57dd2c6847f8566d2" },
    T { dir: "VICII/spritecollisions", prg: "sprite-gfx-hi-hi.prg", limit: 10000000, opts: "", sha256: "9f128258082bd28f647ff9802ae1380874ae4cf40c7260f05ef57dfc945e0728" },
    T { dir: "VICII/spritecollisions", prg: "sprite-gfx-mc-hi.prg", limit: 10000000, opts: "", sha256: "06eb4483efedff1a804bd4d41782dfe8817529054dea1f6e747fc70d1b9ac2da" },
    T { dir: "VICII/spritecollisions", prg: "sprite-gfx-hi-mc.prg", limit: 10000000, opts: "", sha256: "25b1bcd22bc25641bfb02da610701340a9c14152f5968fdee2f80917d7912164" },
    T { dir: "VICII/spritecollisions", prg: "sprite-gfx-mc-mc.prg", limit: 10000000, opts: "", sha256: "9278bed96932588169345e5ec043bf5107de7675279fd93408a052b76119587d" },
];

/// The options every test runs with (VICE's testbench `x64sc-hooks.sh`, minus
/// what only matters for screenshots), plus no sound output and a fixed random
/// seed: VICE seeds its randomness (autostart delay, RAM pattern) from the
/// time, and `CPU/Acid800/cpu_timing.prg` then failed about one run in four on
/// Linux too (2026-12-01); with `-seed 1`, 8 of 8 passed.
pub const BASE_ARGS: &[&str] = &["-default", "-seed", "1", "-model", "c64c", "-warp", "-debugcart", "-jamaction", "1", "-drive8extend", "0", "-sounddev", "dummy"];

/// The testbench's option names as x64sc options.
fn options(opts: &str) -> Vec<&'static str> {
    let mut v = Vec::new();
    for o in opts.split_whitespace() {
        match o {
            "cia-old" => v.extend(["-ciamodel", "0"]),
            "cia-new" => v.extend(["-ciamodel", "1"]),
            "vicii-pal" => v.push("-pal"),
            "vicii-ntsc" => v.extend(["-ntsc", "-power60"]),
            _ => {}
        }
    }
    v
}

/// The options for one test. The caller appends `-directory <dir>` (after
/// these: `-default` would reset it) and then the program: VICE autostarts
/// the last argument, a file name anywhere else makes it fail.
pub fn args(t: &T) -> Vec<String> {
    let mut a: Vec<String> = BASE_ARGS.iter().map(|s| s.to_string()).collect();
    a.extend(options(t.opts).into_iter().map(String::from));
    a.push("-limitcycles".into());
    a.push(t.limit.to_string());
    a
}

/// Downloads (once) and verifies the programs; returns the directory holding
/// `<dir>/<prg>` for every test.
pub fn fetch() -> R<PathBuf> {
    let base = cache().join(format!("testprogs-{REVISION}"));
    for t in TESTS {
        let p = base.join(t.dir).join(t.prg);
        if !p.exists() {
            mkdirs(p.parent().unwrap())?;
            let url = format!("https://svn.code.sf.net/p/vice-emu/code/!svn/bc/{REVISION}/testprogs/{}/{}", t.dir, t.prg);
            let tmp = p.with_extension("part");
            run(Command::new("curl").args(["-sSfL", "-o"]).arg(&tmp).arg(&url))?;
            std::fs::rename(&tmp, &p).map_err(|e| e.to_string())?;
        }
        let sum = output(Command::new("sha256sum").arg(&p))?;
        let got = sum.split_whitespace().next().unwrap_or("");
        if got != t.sha256 {
            let _ = std::fs::remove_file(&p);
            return Err(format!("testprogs {}/{}: SHA-256 {got}, expected {}. Not using it.", t.dir, t.prg, t.sha256));
        }
    }
    Ok(base)
}

/// Runs every test on Linux with `x64sc`; returns the exit codes in `TESTS`
/// order. Kept in the cache until binary, programs or arguments change.
pub fn reference(x64sc: &Path, progs: &Path, vice_dir: &Path, home: &Path) -> R<Vec<i32>> {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    std::fs::read(x64sc).map_err(|e| e.to_string())?.hash(&mut h);
    for t in TESTS {
        (t.dir, t.prg, t.limit, t.opts, t.sha256).hash(&mut h);
    }
    BASE_ARGS.hash(&mut h);
    // Bump when the way a test is run changes (argument order, ...).
    const RUN_FORMAT: u32 = 2;
    RUN_FORMAT.hash(&mut h);
    let key = format!("{:016x}", h.finish());
    let kept = cache().join(format!("testprogs-{REVISION}.linux"));
    if let Ok(s) = std::fs::read_to_string(&kept) {
        if let Some(rest) = s.strip_prefix(&format!("{key}\n")) {
            let v: Vec<i32> = rest.split_whitespace().filter_map(|x| x.parse().ok()).collect();
            if v.len() == TESTS.len() && v.iter().all(|&c| c == 0) {
                return Ok(v);
            }
        }
    }
    eprintln!("xtask: running {} VICE testprogs on Linux for the reference (about two minutes, once)", TESTS.len());
    let mut codes = Vec::new();
    for t in TESTS {
        let prg = progs.join(t.dir).join(t.prg);
        let st = Command::new(x64sc)
            .env_clear()
            .env("HOME", home)
            .args(args(t))
            .arg("-directory")
            .arg(vice_dir)
            .arg(&prg)
            .output()
            .map_err(|e| format!("run {}: {e}", x64sc.display()))?;
        codes.push(st.status.code().unwrap_or(-1));
    }
    // A reference where VICE didn't even run (255 for everything, once: the
    // program path in the wrong place) would let any result "match". VICE's
    // testbench expects 0 from every one of these tests.
    let bad: Vec<String> = TESTS.iter().zip(&codes).filter(|(_, c)| **c != 0).map(|(t, c)| format!("{}/{}: {c}", t.dir, t.prg)).collect();
    if !bad.is_empty() {
        return Err(format!("testprogs on Linux: {} of {} did not pass, so the reference is unusable: {}", bad.len(), TESTS.len(), bad.join(", ")));
    }
    let text = format!("{key}\n{}\n", codes.iter().map(|c| c.to_string()).collect::<Vec<_>>().join(" "));
    std::fs::write(&kept, text).map_err(|e| e.to_string())?;
    Ok(codes)
}
