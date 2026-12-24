# Known issues

What we know doesn't work yet, or not as you would expect, on `main`. Found by the first run over every milestone on one real
install, 22 December 2026. An issue leaves this list in the pull request that fixes it, with the test that shows it.

| What | Until it is fixed |
|---|---|
| **A backup is not encrypted.** It holds everything, customers' phone numbers too. | Keep it on an encrypted disk, or encrypt it yourself |
| **A name in Tamil stops its paper on a new install:** the document is refused, asking for a font. The install copies the fonts for Latin letters and Chinese only. | Copy `NotoSansTamil-Regular.ttf` (Debian and Ubuntu: `fonts-noto-core`) into the `fonts` folder of the install; it is used at once |
| **A change made directly in the database isn't always found.** The audit chain covers every event and what it wrote in the books from core migration 0082 on. A change to the books of earlier events, something added to them, or a change to their reason, source or time isn't found; nor is one to a customer, an item, a setting, a rule, a permission or a key. And somebody with the administrator's password can work out the whole chain anew | `tql audit verify` says from which event on the books are covered (`covered_from`). Note a `latest_hash` outside the machine now and then (OPERATING.md, "The nightly checks"). Keep the database's password to yourself, and compare a backup when in doubt; the fix is planned |
