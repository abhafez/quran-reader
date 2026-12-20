#!/usr/bin/env python3
"""Rebuild data/text/*.json: {surah: [[word, ...] per aya]} in each riwaya's own numbering.

Hafs comes from the Quran.com API. Warsh and As-Soosi come from the King Fahd Complex data at
github.com/thetruetruth/quran-data-kfgqpc, which is also the source of their fonts in assets/.
"""
import json
import urllib.request
from pathlib import Path

OUT = Path(__file__).resolve().parent.parent / "data" / "text"
KFGQPC = "https://raw.githubusercontent.com/thetruetruth/quran-data-kfgqpc/main"


def get(url):
    request = urllib.request.Request(url, headers={"User-Agent": "curl/8"})
    with urllib.request.urlopen(request, timeout=60) as response:
        return json.load(response)


def hafs():
    surahs = {}
    for s in range(1, 115):
        ayat, page = [], 1
        while page:
            d = get(f"https://api.quran.com/api/v4/verses/by_chapter/{s}?words=true&word_fields=text_qpc_hafs&per_page=50&page={page}")
            for v in d["verses"]:
                ayat.append([w["text_qpc_hafs"] for w in v["words"] if w["char_type_name"] == "word"])
            page = d["pagination"]["next_page"]
        surahs[str(s)] = ayat
    return surahs


def has_letters(token):
    return any("\u0621" <= c <= "\u064a" or c in "\u0671\u06d2" for c in token)


def kfgqpc(path):
    surahs = {}
    for aya in get(f"{KFGQPC}/{path}"):
        words, mark = [], ""
        for token in aya["aya_text"].replace("\u200f", "").replace("\u200d", "").split():
            if all("\u0660" <= c <= "\u0669" for c in token):
                continue  # the aya number
            if has_letters(token):
                words.append(mark + token)
                mark = ""
            else:
                mark += token + " "  # quarter marks travel with the next word
        if mark:
            words[-1] += " " + mark.strip()
        surahs.setdefault(str(aya["sura_no"]), []).append(words)
    return surahs


for name, text in {
    "hafs": hafs(),
    "warsh": kfgqpc("warsh/data/warshData_v10.json"),
    "soosi": kfgqpc("soosi/data/SoosiData09.json"),
}.items():
    OUT.mkdir(parents=True, exist_ok=True)
    (OUT / f"{name}.json").write_text(json.dumps(text, ensure_ascii=False, separators=(",", ":")))
    print(name, sum(len(a) for s in text.values() for a in s), "words")
