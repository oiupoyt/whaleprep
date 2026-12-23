"""Read the original question file without running anything inside it."""
import hashlib
import pickle
import re
from datetime import datetime
from pathlib import Path

SOURCE = Path.home() / ".cache/whaleprep-source-v007.pkl"  # release v007, 1762787474-DataBaseChapters-v007.pkl
SHA256 = "7f6ac2edccbaf9d7c23bfc8c214e0cc658ebbb8f25a78280e250bf7ceb5b4a9a"


class UnsafePickle(Exception): ...


class HashMismatch(Exception): ...


class _Bag:
    def __setstate__(self, s): self.__dict__.update(s)


class _Safe(pickle.Unpickler):
    OK = {("core.chapter", "Chapter"), ("core.question", "Question")}

    def find_class(self, module, name):
        if (module, name) not in self.OK: raise UnsafePickle(f"{module}.{name}")
        return type(name, (_Bag,), {})


def read_source(path=SOURCE, check_hash=True):
    """Every question as a plain dict, in source order, with its chapter's parent_subject."""
    path = Path(path)
    if check_hash:
        with open(path, "rb") as f:
            got = hashlib.file_digest(f, "sha256").hexdigest()
        if got != SHA256: raise HashMismatch(f"{path}: {got}")
    with open(path, "rb") as f:
        chapters = _Safe(f).load()
    return [{**vars(q), "parent_subject": c.parent_subject}
            for c in chapters.values() for q in c.question_dict.values()]


_TITLE = re.compile(r"JEE Main (\d{4}) \(Online\) (\d{1,2})(?:st|nd|rd|th) (\w+) (Morning|Evening) (?:Slot|Shift)")


def parse_title(title):
    """("2025-04-07", 2) for a paper named by date and shift, otherwise None."""
    m = _TITLE.fullmatch(title or "")
    if not m: return None
    year, day, month, shift = m.groups()
    date = datetime.strptime(f"{day} {month} {year}", "%d %B %Y")
    return date.strftime("%Y-%m-%d"), 1 if shift == "Morning" else 2
