#!/usr/bin/env python3
"""Whether the words quoted in a country pack still stand on the tax authority's pages (milestone M8, task 7a).

Run before a release: python3 quotations.py [pack.toml ...]. It fetches each page a comment names, and compares its "Last
updated" day and every quotation word for word. Exit 1 when one is gone. It needs the network, so no check runs it.
"""
import html.parser
import pathlib
import re
import sys
import urllib.request

ROOT = pathlib.Path(__file__).resolve().parents[3]
SITE = "https://www.iras.gov.sg/taxes/goods-services-tax-(gst)/"
PAGES = {
    "Prevailing GST rate": "charging-gst-(output-tax)/when-to-charge-goods-and-services-tax-(gst)/prevailing-rate-of-9",
    "Goods and Services Tax (GST): What it is and how it works": "basics-of-gst/goods-and-services-tax-(gst)-what-it-is-and-how-it-works",
    "Completing GST returns (F5/F8)": "filing-gst/completing-gst-returns",
    "Invoicing customers": "basics-of-gst/invoicing-price-display-and-record-keeping/invoicing-customers",
    "Conditions for claiming input tax": "claiming-gst-(input-tax)/conditions-for-claiming-input-tax",
    "Supplies exempt from GST": "charging-gst-(output-tax)/when-is-gst-not-charged/supplies-exempt-from-gst",
    "Out-of-scope supplies": "charging-gst-(output-tax)/when-is-gst-not-charged/out-of-scope-supplies",
    "Exporting of goods": "charging-gst-(output-tax)/when-to-charge-0-gst-(zero-rate)/exporting-of-goods",
}
SOURCE = re.compile(r'IRAS, "([^"]+)", last updated ([^,]+), read [^:]+:((?:\s*"[^"]+")+)')


class Words(html.parser.HTMLParser):
    """A page's own text, without its scripts."""

    def __init__(self):
        super().__init__()
        self.said, self.hidden = [], 0

    def handle_starttag(self, tag, attrs):
        self.hidden += tag in ("script", "style", "noscript")
        self.said.append(" " if tag in ("p", "li", "tr", "td", "th", "div", "br", "h1", "h2", "h3", "h4") else "")

    def handle_endtag(self, tag):
        if tag in ("script", "style", "noscript") and self.hidden:
            self.hidden -= 1

    def handle_data(self, data):
        if not self.hidden:
            self.said.append(data)


def plain(text):
    return re.sub(r"\s+", " ", text.replace("\xa0", " ")).strip()


def page(name):
    asked = urllib.request.Request(SITE + PAGES[name], headers={"User-Agent": "quotation-check"})
    with urllib.request.urlopen(asked, timeout=30) as answer:
        words = Words()
        words.feed(answer.read().decode("utf-8", "replace"))
    return plain("".join(words.said))


def quoted(pack):
    """The comments of a pack: each source as (page, day, its quotations)."""
    comments = "\n".join(line[1:].strip() if line.startswith("#") else "\x00" for line in pack.read_text().splitlines())
    text = re.sub(r"[ \n]+", " ", comments)
    return [(name, day, re.findall(r'"([^"]+)"', quotes)) for name, day, quotes in SOURCE.findall(text)]


def main(packs, page=page):
    pages, checked, gone = {}, 0, []
    for pack in packs:
        for name, day, quotes in quoted(pack):
            if name not in PAGES:
                gone.append(f"{pack.name}: no address for the page {name!r}")
                continue
            text = pages.setdefault(name, None) or page(name)
            pages[name] = text
            if f"Last updated {day}" not in text:
                gone.append(f"{pack.name}: {name}: no longer last updated {day}")
            for quote in quotes:
                checked += 1
                if plain(quote) not in text:
                    gone.append(f"{pack.name}: {name}: gone: {quote!r}")
    print(f"{checked} quotations on {len(pages)} pages, {len(gone)} to look at")
    print("\n".join(gone))
    return 1 if gone or not checked else 0


if __name__ == "__main__":
    named = [pathlib.Path(name) for name in sys.argv[1:]]
    sys.exit(main(named or sorted((ROOT / "packs" / "country").glob("*.toml"))))
