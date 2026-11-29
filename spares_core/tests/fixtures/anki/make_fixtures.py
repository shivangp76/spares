"""Makes the Anki packages the `.apkg` import tests read, with Anki's own library.

    <python with anki> -I make_fixtures.py [out_dir]

Any Python with the `anki` package works: Anki's launcher installs one in
`~/Library/Application Support/AnkiProgramFiles/.venv/bin/python3` on macOS (and
`~/.local/share/AnkiProgramFiles/.venv/bin/python3` on Linux), or `pip install anki` in a venv.
It writes, from one collection:

- `everything.apkg`: Anki 23.10+'s default export, `collection.anki21b` (zstd) with protobuf
  media, scheduling and media included.
- `everything_legacy.apkg`: the same with "Support older Anki versions", `collection.anki21`
  (and the `collection.anki2` placeholder), JSON media.
- `everything_no_scheduling.apkg`: the default export without scheduling, as a shared deck is.

`spares_core/src/adapters/impls/anki/apkg_tests.rs` says what each note is for and checks what
spares makes of it: keep the two in step. The packages' ids and timestamps change on every run,
which the tests don't depend on; the notes and cards don't.
"""

import os
import shutil
import struct
import sys
import tempfile
import zlib

from anki.collection import Collection, ExportAnkiPackageOptions
from anki.decks import DeckId
from anki.scheduler.v3 import CardAnswer


def png(width: int, height: int, shade: int) -> bytes:
    """A grey PNG of `width` x `height`, its bytes differing by `shade`."""

    def chunk(kind: bytes, data: bytes) -> bytes:
        body = kind + data
        return struct.pack(">I", len(data)) + body + struct.pack(">I", zlib.crc32(body))

    header = struct.pack(">IIBBBBB", width, height, 8, 0, 0, 0, 0)  # 8-bit greyscale
    rows = b"".join(b"\x00" + bytes([shade]) * width for _ in range(height))
    return (
        b"\x89PNG\r\n\x1a\n"
        + chunk(b"IHDR", header)
        + chunk(b"IDAT", zlib.compress(rows))
        + chunk(b"IEND", b"")
    )


# Not a real MP3: the importer stores media as bytes, and Anki doesn't check them
MP3 = b"ID3\x03\x00\x00\x00\x00\x00\x00fake mp3 for the spares fixtures"


def main() -> None:
    out_dir = os.path.abspath(
        sys.argv[1] if len(sys.argv) > 1 else os.path.dirname(__file__)
    )
    work = tempfile.mkdtemp(prefix="spares-anki-fixtures-")
    try:
        col = Collection(os.path.join(work, "collection.anki2"))
        build(col, work)
        for name, legacy, scheduling in [
            ("everything.apkg", False, True),
            ("everything_legacy.apkg", True, True),
            ("everything_no_scheduling.apkg", False, False),
        ]:
            path = os.path.join(out_dir, name)
            options = ExportAnkiPackageOptions(
                with_scheduling=scheduling,
                with_deck_configs=scheduling,
                with_media=True,
                legacy=legacy,
            )
            count = col.export_anki_package(out_path=path, options=options, limit=None)
            print(f"{name}: {count} notes")
        col.close()
    finally:
        shutil.rmtree(work)


def notetype(col: Collection, name: str):
    model = col.models.by_name(name)
    assert model, name
    return model


def add(col: Collection, model_name: str, fields: list[str], deck: str, tags: str = ""):
    model = notetype(col, model_name)
    note = col.new_note(model)
    for i, value in enumerate(fields):
        note.fields[i] = value
    note.tags = tags.split()
    col.add_note(note, DeckId(col.decks.id(deck)))
    return note


def answer(col: Collection, card, rating: int) -> None:
    states = col._backend.get_scheduling_states(card.id)
    choice = {
        1: CardAnswer.AGAIN,
        2: CardAnswer.HARD,
        3: CardAnswer.GOOD,
        4: CardAnswer.EASY,
    }[rating]
    card.start_timer()
    col.sched.answer_card(
        col.sched.build_answer(card=card, states=states, rating=choice)
    )


def build(col: Collection, work: str) -> None:
    # FSRS, so reviewed cards keep their memory state and desired retention in `data`
    col.set_config("fsrs", True)
    conf = col.decks.config_dict_for_deck_id(DeckId(1))
    conf["desiredRetention"] = 0.85
    col.decks.update_config(conf)

    media = col.media
    for name, data in [
        ("cell.png", png(4, 4, 0x40)),
        (
            "my diagram ü.png",
            png(4, 4, 0x80),
        ),  # spaces and a non-ASCII letter in its name
        ("hello.mp3", MP3),
    ]:
        stored = media.write_data(name, data)
        assert stored == name, (name, stored)

    # Basic, in a nested deck, with an image, bold text, a hierarchical tag and a flag
    basic = add(
        col,
        "Basic",
        [
            'What organelle is this? <img src="cell.png"><br><b>Hint</b>: energy',
            "Mitochondria",
        ],
        "Science::Biology",
        "bio::cells vocab",
    )
    # Basic (and reversed card), with audio on the back
    reversed_note = add(
        col,
        "Basic (and reversed card)",
        ["bonjour", "hello [sound:hello.mp3]"],
        "Languages::French",
        "french",
    )
    # Basic (optional reversed card): one with the reverse, one without
    add(
        col, "Basic (optional reversed card)", ["chat", "cat", "y"], "Languages::French"
    )
    add(
        col, "Basic (optional reversed card)", ["chien", "dog", ""], "Languages::French"
    )
    # Basic (type in the answer)
    add(col, "Basic (type in the answer)", ["2 + 2 =", "4"], "Default", "math")
    # Cloze: hints, MathJax, a repeated number, a gap in the numbers, Back Extra
    cloze = add(
        col,
        "Cloze",
        [
            r"The derivative of \(x^2\) is {{c1::\(2x\)::power rule}}, "
            r"of \(\sin x\) {{c2::\(\cos x\)}}, and again {{c1::by the power rule}}; "
            r"\[\int_0^1 x\,dx = {{c4::\frac{1}{2} }}\]",
            "From <i>Calculus</i>, chapter 3",
        ],
        "Math::Calculus",
        "math::calculus",
    )
    # Cloze whose answer has `::` in it (Anki splits a hint at the first `::`, so this is
    # answer `std`, hint `vector`), and an image in a cloze
    add(
        col,
        "Cloze",
        [
            'In C++, {{c1::std::vector}} is a dynamic array: {{c2::<img src="my diagram ü.png">}}',
            "",
        ],
        "Programming",
        "cpp",
    )
    # A cloze inside inline MathJax, nested clozes, and a hint after a second `::` (Anki splits
    # at the first, so its answer is `a`, hint `b::c`)
    add(
        col,
        "Cloze",
        [
            r"Pythagoras: \(a^2 + {{c1::b^2}} = c^2\); {{c2::outer {{c3::inner}} text}}; "
            "{{c4::a::b::c}}",
            "",
        ],
        "Math",
    )
    # HTML a converter has to get right: lists, entities, a literal dollar, stars and braces
    add(
        col,
        "Basic",
        [
            "Prices: $5 and $10 &amp; a <ul><li>first</li><li>second</li></ul>"
            "<div>a *literal* star and {{double braces}}</div>",
            "&lt;tag&gt; &nbsp;done",
        ],
        "Default",
    )
    # A custom note type with three fields and one template
    custom = col.models.new("Vocab (spares fixture)")
    for field in ["Word", "Meaning", "Example"]:
        col.models.add_field(custom, col.models.new_field(field))
    template = col.models.new_template("Card 1")
    template["qfmt"] = "{{Word}}"
    template["afmt"] = "{{FrontSide}}<hr id=answer>{{Meaning}}<br>{{Example}}"
    col.models.add_template(custom, template)
    col.models.add(custom)
    add(
        col,
        "Vocab (spares fixture)",
        ["serendipity", "a happy accident", "Finding it was serendipity."],
        "Default",
    )

    # Image Occlusion (Anki 23.10+'s own note type)
    io_model = col.models.by_name("Image Occlusion")
    image = os.path.join(work, "occluded.png")
    with open(image, "wb") as f:
        f.write(png(200, 100, 0xC0))
    col.add_image_occlusion_note(
        notetype_id=io_model["id"],
        image_path=image,
        occlusions="{{c1::image-occlusion:rect:left=.1:top=.1:width=.3:height=.2:oi=1}}"
        "{{c2::image-occlusion:ellipse:left=.5:top=.5:rx=.1:ry=.1:oi=1}}",
        header="Label the parts",
        back_extra="",
        tags=["anatomy"],
    )

    # Scheduling
    card = basic.cards()[0]
    for rating in [3, 3, 1, 3]:
        card.load()
        answer(col, card, rating)
    col.set_user_flag_for_cards(1, [card.id])  # red

    forward, backward = reversed_note.cards()
    answer(col, forward, 4)
    col.set_user_flag_for_cards(4, [forward.id])  # blue
    col.sched.suspend_cards([backward.id])

    c1, c2, c4 = cloze.cards()
    answer(col, c1, 3)
    col.set_user_flag_for_cards(7, [c1.id])  # purple
    col.sched.bury_cards([c2.id], manual=True)  # queue -3
    col.sched.set_due_date([c4.id], "5")  # a manual reschedule in the revlog (type 4)

    # A filtered deck holding the reversed note's forward card
    did = col.decks.new_filtered("Filtered (spares fixture)")
    deck = col.decks.get(did)
    deck["terms"] = [[f"cid:{forward.id}", 10, 0]]
    col.decks.save(deck)
    col.sched.rebuild_filtered_deck(did)


if __name__ == "__main__":
    main()
