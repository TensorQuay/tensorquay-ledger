# Verification report: M8: who holds a key, and a key that guesses

| | |
|---|---|
| Milestone | M8 |
| Task | seeing the keys that work, taking one back, and slowing one that tries what is not there |
| Cases | the tests below (`crates/ledgerd/tests/keys.rs`, `approval_page.rs`, `shop_from_nothing.rs`) |
| Date | 25 December 2026 |
| Base | `91fbd84` (main, the feed of events shows what is in reach) |
| Verdict | **Done.** Red first on main's sources, every break caught, the whole check passes |

## What was wrong

1. **A sign-in that was taken away left its open pages alive.** After `signin revoke`, or a new phone enrolled in the old one's place, a page already
   open on the old phone could still approve, until its ten minutes were over.
2. **A role that manages access at one shop listed everybody's sign-ins.**
3. **Nobody could see which keys work,** whose they are, or whether a lost one is still in use; and a person could not end their own agent's key.
4. **A key could try address after address** and nobody was told.

## What was changed (core migration 0084, registry m8.16)

- **`credential list`** shows the keys that work, whose they are, and the hour each was last used: never a key, never a digest. Who doesn't see
  the whole business finds their own and their agents'. `signin list` keeps to the same.
- **`credential takeback`,** and a button on the connect page: a person ends a key of their own or of their agent. No agent can.
- **Taking a sign-in away ends its open pages at once,** in the same transaction, whatever way it was taken away.
- **A key that tries thirty different things within five minutes rests for fifteen:** addresses, commands, reads or tools that aren't there or that
  it may not use. The owner finds a task, its person a sentence on the connect page. The same request again counts once.
- **Nobody can slow a colleague's key:** a try counts only when the key's secret is right. The pages carry no key, so no sign-in is slowed.
- **On a phone** each value in the list of keys has its name beside it, and the times are the shop's own.

## What it must do

| Promise | Tests |
|---|---|
| the owner sees which keys work | `the_owner_sees_which_keys_work` |
| a person ends their own agent's key, no agent does | `a_person_takes_back_their_own_agent_s_key`, `a_lost_key_is_taken_back_on_the_connect_page` |
| a key that guesses rests, it alone, and the owner is told | `a_key_that_guesses_is_slowed_and_the_owner_is_told` |
| each way to guess counts | `every_way_to_guess_counts` |
| the same key in large letters is the same key | `a_key_is_the_same_however_its_id_is_written` |
| a wrong secret slows nobody and is no use of the key | `nobody_locks_a_colleague_out` |
| a role at one shop lists its own only | `a_role_at_one_shop_does_not_list_everybody_s_keys`, `…_sign_in` |
| a sign-in taken away, or replaced, ends its pages | `a_revoked_sign_in_ends_its_open_sessions`, `a_new_enrolment_ends_the_old_one_s_sessions` |
| a till that repeats a refused read goes on selling | `a_till_that_repeats_a_forbidden_read_goes_on_selling` (passes on main too, where nothing is counted: its proof is the breaks) |
| a key that asks where it is is told | `the_front_door_answers_a_key` |

## Not done

- **A sign-in overtaken by a new enrolment within milliseconds** may take the old phone's right code once.
- **What is counted is kept in memory:** a restart of the service forgets it, and a resting key works again.
- **No install was made with this build.** The end-to-end run looks at the connect page 360 px wide there, with two keys, one resting: 564 checks,
  counted and not yet seen. In a practice shop it stays at 529.

## Red and green

| Run | Evidence | What it shows |
|---|---|---|
| Red | `evidence/keys.red.log` | the new tests on main's sources: 12 fail, the till's passes. Three approve or list what they must not; the others show what isn't there |
| Green | `evidence/keys.green.log` | 1,445 tests: the kernel, the gate, the services, `tql` and the service |
| A shop's whole life | `evidence/keys-shop.green.log` | the end-to-end run in a practice shop on this build: 529 of 529. One key there tried every command, and is made to rest now: the run uses one for twenty |
| Breaks | `evidence/keys-breaks.red.log` | 35 of 35 caught |
| Older breaks | `evidence/keys-older-1.red.log` to `-3.red.log` | 9 of 9 caught: whose task it is, exports through the seam, what the list of sign-ins gives |
| The whole check | `evidence/keys-workspace.green.log` | `check: all passed`, on main: 1,839 tests pass, none fails, 5 are ignored; 2,646 break anchors, each on one line |

**Three older tests failed at first.** Two hold the order of the commands: the new ones stood in the middle of the list and stand at its end now. One
sent every command by one key, and has a key for each now. The one break of a series is chosen by its words now in two older scripts, too.

**Found by the first run:** a key that only tried what isn't there stood as "never" used beside "resting". Such a try is a use now, when its secret is
right.

## Run it again

```
scripts/capped cargo build -p tql -p ledgerd     # the tests run the programs that are built
scripts/capped cargo test -p ledgerd --test keys --test approval_page
verification/M8/keys-mutations.sh                # exits 1 when every break is caught
scripts/check
```
