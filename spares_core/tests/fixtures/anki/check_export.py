"""Imports a package spares exported into a new Anki collection, with Anki's own library, and
checks what Anki makes of it: every note imported, its media found, its flags, suspended and
buried cards, and its reviews.

    SPARES_APKG_OUT=/tmp/spares.apkg cargo test -p spares_core --lib writes_a_package -- --ignored
    <python with anki> -I check_export.py /tmp/spares.apkg

See make_fixtures.py for a Python with `anki`.
"""

import os
import shutil
import sys
import tempfile

from anki.collection import (
    Collection,
    ImportAnkiPackageOptions,
    ImportAnkiPackageRequest,
)


def main() -> None:
    package = os.path.abspath(sys.argv[1])
    work = tempfile.mkdtemp(prefix="spares-anki-check-")
    try:
        col = Collection(os.path.join(work, "collection.anki2"))
        request = ImportAnkiPackageRequest(
            package_path=package,
            options=ImportAnkiPackageOptions(
                with_scheduling=True, with_deck_configs=True
            ),
        )
        log = col.import_anki_package(request)
        print(
            f"imported {len(log.log.new)} notes, {len(log.log.conflicting)} conflicting"
        )
        problems = []
        notes = [col.get_note(nid) for nid in col.find_notes("")]
        for note in notes:
            cards = note.cards()
            if not cards:
                problems.append(f"note {note.id} has no cards: {note.fields[0]!r}")
            for card in cards:
                question = card.question()
                if "{{c" in question or "![](" in question:
                    problems.append(f"card {card.id} shows markup: {question!r}")
        missing = col.media.check().missing
        if missing:
            problems.append(f"missing media: {missing}")
        flags = sorted({c.user_flag() for n in notes for c in n.cards()})
        queues = sorted({c.queue for n in notes for c in n.cards()})
        reviews = col.db.scalar("SELECT COUNT(*) FROM revlog")
        print(f"notes {len(notes)}, flags {flags}, queues {queues}, reviews {reviews}")
        for note in notes:
            print("  ", note.fields[0][:100].replace("\n", " "))
        col.close()
        if problems:
            print("PROBLEMS:")
            for problem in problems:
                print("  ", problem)
            sys.exit(1)
        print("OK")
    finally:
        shutil.rmtree(work)


if __name__ == "__main__":
    main()
