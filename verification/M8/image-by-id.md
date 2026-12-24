# Verification report: M8: an install runs its own image

| | |
|---|---|
| Milestone | M8 |
| Task | two installs of different builds on one machine; a name in Tamil on a new install |
| Cases | OPC-006 to OPC-009 (and OPC-001, which asks for the image itself now) |
| Date | 25 December 2026 |
| Base | `4c3d4c8` (main, the approval page on a phone) |
| Verdict | **Done.** Red first on main's two scripts, every break caught, the whole check passes |

## What was wrong

1. **An operator's command could run another build than the install's service.** Every build of one version number gives its image the same name, and
   the name moves to the newest. `scripts/ledgerd` started the image by that name. With two installs of different builds on a machine, a job, a pack or
   a new owner's credential on the older install ran the newer program on the older one's database.
2. **`scripts/install` used the name too,** after its image was made. Another install made at the same moment could take the name in between; the
   schema, the owner and the service then came from the other one's image.
3. **The older install's image could be gone altogether.** Docker with the containerd image store (tried on 29.8) drops an image when a build takes its
   last name, also while a container runs from it. The service goes on; nothing else can be started from the image.
4. **A name in Tamil stopped its paper on a new install.** The install copied the fonts for Latin letters and Chinese only.

**Who is affected by 1 to 3:** whoever has more than one install on a machine, of different builds; and whose upgrade stopped after its image was made
and before the service was made anew: until the upgrade is run to its end, the name is the new image's while the old service goes on. (The second is read
in the script, not tried.)

## What was changed

- **`scripts/ledgerd`** runs the image the service runs, by its id. Where that image is gone (3), it runs nothing,
  ends with 78 and says what helps: the install run again.
- **`scripts/install`** reads the image's id once and runs everything by it: the schema, a backup's checks, the owner, the service, the copy of `tql`.
  The https proxy's image likewise.
- **Each install gives its image a name of its own,** `tensorquay-ledgerd:ledger-<name>`, so another install's build can't take it away. While an install
  is being made the new image has a second name, so the one that still runs keeps its own. `--remove` takes both away.
- **An upgrade gives the install's name to the new image, and the image before it is gone then.** The way back is the backup, with the older version's
  programs, as before; OPERATING.md says so.
- **Noto Sans Tamil** is copied with the other two fonts, where the machine has it.
- **Seen by an owner:** `docker ps` shows the image's number for a new install's service, not its name.
- An install made before keeps its fonts folder as it is: OPERATING.md, "Upgrading", has the one line that adds the font.
- `verification/M7/T8c-voucher-mutations.sh` can run a part of its breaks (`ONLY`), as others can.

## What it must do

| Promise | Case |
|---|---|
| an operator's command runs the program the install's service runs | OPC-001, OPC-006 |
| two installs of two different builds both answer afterwards, each by its own image | OPC-009 |
| where that image is gone: exit 78 and what helps, and the install run again mends it | OPC-006, OPC-007 |
| an install ends well, on its own image, though its name was taken meanwhile; its own name goes with the install | OPC-007 |
| a new install draws a name in Latin letters, Chinese and Tamil | OPC-008 |

**An install made before this change** started its service by the name, a new one by the id, so on a new one the name does no harm. OPC-006 therefore also
stands up a service of the older kind. Without it, the break that takes the image by the name again was not noticed. On main that check already fails
earlier: the image it needs is gone by then.

The second build of OPC-009 has the same two programs and one line more in its Dockerfile: another image, not another version of the program.

The other image in OPC-006 and 007 can only fail, so whatever runs it is seen. On main the second check of OPC-007 (which image the service runs) holds
all the same: there the install stops before it touches the service, and the old one goes on. The break that starts the service by the name is what it
is for.

## Not run in this change

- `T10a-tls` and `T7c-install` have breaks near the lines changed here, and make an install for each. Their promises are in `install_test.sh`, which
  is in green; the two series are to be run whole with the next round of all of them.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/image-by-id.red.log` | on main's two scripts: 9 of 49 checks fail, in OPC-001 and OPC-006 to 009; the other 40 pass |
| Green | `evidence/image-by-id.green.log` | `ledgerd_test.sh` 49 checks, `install_test.sh` 90, all pass |
| Breaks | `evidence/image-by-id-breaks.red.log` | 6 of 6 caught |
| Older breaks | `evidence/image-by-id-older-1.red.log` | 2 of 2 caught: the fonts' folder |
| The whole check | `evidence/image-by-id-workspace.green.log` | `check: all passed`, on main: 1,806 tests pass, none fails, 5 are ignored; 2,582 break anchors, each on one line |

## Run it again

```
scripts/tests/ledgerd_test.sh                    # makes an install of its own, and removes it
scripts/tests/install_test.sh
ONLY="^(the image is taken by the name|the service's image has no name|an image that is gone|the install's schema is made by whatever|the service is started by the name|an install without the font for Tamil)" \
  verification/M7/T11a-operator-mutations.sh     # exits 1 when every break is caught
ONLY="^the fonts (folder not given|copied again)" verification/M7/T8c-voucher-mutations.sh
scripts/check
```
