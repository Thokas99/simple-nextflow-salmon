#!/usr/bin/env python3
"""Regenerate the simulated dataset in this directory (deterministic, standard library only).

Six random transcripts with relative abundances 1:2:4:8:16:32 (ENST000001.1 is the rarest), one
decoy sequence standing in for the genome, and paired 75 bp reads simulated from the transcripts.
Sample S1 has two lanes and sample S2 one. The samplesheet lists S1's lane 2 before lane 1 on
purpose, so a pipeline that follows row order instead of sorted lane order is detectable.

    python3 tests/fixtures/sim/generate.py

Run from anywhere; output is byte-identical on every run (gzip headers carry no timestamp).
"""

import gzip
import io
import random
from pathlib import Path

HERE = Path(__file__).resolve().parent
RELEASE, PATCH = 50, 14
WEIGHTS = [1, 2, 4, 8, 16, 32]
PAIRS = {"S1_lane1": 600, "S1_lane2": 600, "S2": 900}
COMPLEMENT = str.maketrans("ACGT", "TGCA")


def write_gz(path, text):
    path.parent.mkdir(parents=True, exist_ok=True)
    with open(path, "wb") as raw, gzip.GzipFile(fileobj=raw, mode="wb", mtime=0, filename="") as gz:
        gz.write(text.encode())


def main():
    rng = random.Random(11)
    bases = lambda n: "".join(rng.choice("ACGT") for _ in range(n))
    transcripts = {f"ENST{i:06d}.1": bases(900 + 100 * i) for i in range(1, 7)}
    ref = HERE / "reference" / "raw"
    write_gz(ref / f"gencode.v{RELEASE}.transcripts.fa.gz", "".join(f">{t} simulated\n{s}\n" for t, s in transcripts.items()))
    write_gz(ref / f"GRCh38.p{PATCH}.genome.fa.gz", f">chrDecoy simulated decoy\n{bases(6000)}\n")
    gtf = "".join(
        f'chrDecoy\tsim\ttranscript\t{i * 100}\t{i * 100 + len(s) - 1}\t.\t+\t.\t'
        f'gene_id "ENSG{i:06d}.1"; transcript_id "{t}"; gene_name "GENE{i}"; gene_type "protein_coding";\n'
        for i, (t, s) in enumerate(transcripts.items(), 1)
    )
    write_gz(ref / f"gencode.v{RELEASE}.chr_patch_hapl_scaff.annotation.gtf.gz", gtf)

    names = list(transcripts)
    for stem, pairs in PAIRS.items():
        r = random.Random(f"reads-{stem}")
        one, two = io.StringIO(), io.StringIO()
        for k in range(pairs):
            t = r.choices(names, WEIGHTS)[0]
            seq = transcripts[t]
            length = r.randint(200, 300)
            start = r.randint(0, len(seq) - length)
            fragment = seq[start:start + length]
            read1, read2 = fragment[:75], fragment[-75:].translate(COMPLEMENT)[::-1]
            one.write(f"@{t}_{k}/1\n{read1}\n+\n{'I' * 75}\n")
            two.write(f"@{t}_{k}/2\n{read2}\n+\n{'I' * 75}\n")
        write_gz(HERE / "fastq" / f"{stem}_R1.fastq.gz", one.getvalue())
        write_gz(HERE / "fastq" / f"{stem}_R2.fastq.gz", two.getvalue())

    rows = [("S1", "S1_lane2"), ("S1", "S1_lane1"), ("S2", "S2")]
    sheet = "sample,fastq_1,fastq_2\n" + "".join(
        f"{s},tests/fixtures/sim/fastq/{stem}_R1.fastq.gz,tests/fixtures/sim/fastq/{stem}_R2.fastq.gz\n" for s, stem in rows
    )
    (HERE / "samplesheet.csv").write_text(sheet)


if __name__ == "__main__":
    main()
