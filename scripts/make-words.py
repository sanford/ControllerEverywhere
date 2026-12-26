#!/usr/bin/env python3
"""Makes crates/core/src/words.txt, the words that typing suggests, commonest
first: make-words.py FREQ SCOWL BAD

FREQ   https://github.com/hermitdave/FrequencyWords  content/2018/en/en_full.txt
SCOWL  http://app.aspell.net/create  size 60, US and GB, diacritics stripped
BAD    https://github.com/LDNOOBW/List-of-Dirty-Naughty-Obscene-and-Otherwise-Bad-Words  en

Run it with python3 -I, since those are downloads.
"""
import re, sys

freq, scowl, bad = (open(p, encoding="utf-8").read() for p in sys.argv[1:4])
words = set(scowl.split("\n---\n", 1)[1].split())
KEEP_CAPS = {"I", "OK", "TV", "PC", "US", "UK", "USA", "FBI", "CIA", "DNA", "NASA"}
case = {}
for w in sorted(words):  # Capitals sort first, so a small one replaces them.
    if re.fullmatch(r"[A-Za-z]+", w) and (not (w.isupper()) or w in KEEP_CAPS):
        case[w.lower()] = w
case.update({w.lower(): w for w in ("I", "English", "American", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday")})
case.pop("us", None); case["us"] = "us"
for one in "bcdefghjklmnopqrstuvwxyz":
    case.pop(one, None)

# People can type whatever they like, but we won't bring these up.
health = {"sex", "sexual", "sexuality", "sexually", "breasts", "vagina", "penis", "nude", "nudity", "anus", "rectum", "genitals"}
never = set(bad.lower().split("\n")) - health
stems = re.compile(r"fuck|shit|cunt|nigg|faggot|whore|bitch|slut|cocksuck|asshole|retard")

# The counts split these in two, which also inflates "don" and "won".
SPLIT = {"don", "won", "ain", "ll", "ve", "re", "isn", "wasn", "didn", "doesn", "couldn", "wouldn", "shouldn", "aren", "weren", "hasn", "haven", "hadn", "wanna", "gonna", "gotta"}
contractions = {
    10: "I'm it's don't", 30: "that's you're can't I'll", 60: "he's didn't we're I've she's let's what's there's they're",
    110: "I'd you'll won't doesn't isn't we'll couldn't wasn't he'll you've it'll", 200: "here's wouldn't who's haven't where's we've you'd they'll how's aren't shouldn't",
    400: "she'll they've he'd we'd hasn't she'd weren't that'll they'd hadn't everything's something's everyone's", 1500: "who'd who'll there'll what'll it'd mustn't needn't",
}
out = []
for line in freq.splitlines():
    w = line.rsplit(" ", 1)[0]
    if w in case and w not in SPLIT and w not in never and not stems.search(w):
        out.append(case[w])
    if len(out) == 30000:
        break
for rank in sorted(contractions, reverse=True):
    out[rank:rank] = contractions[rank].split()
seen = set()
out = [w for w in out if not (w in seen or seen.add(w))]
open("crates/core/src/words.txt", "w").write("\n".join(out) + "\n")
print(len(out), "words;", " ".join(out[:60]))
