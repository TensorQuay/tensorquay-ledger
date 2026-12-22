# 0021. Our own books without an outside accountant, and what the country pack may claim

| | |
|---|---|
| Date | 22 December 2026 |
| Status | Accepted, 22 December 2026 (the founder: the company has no accounting firm, and the maintainers' agent keeps its books) |
| Concerns | `../design/m8-shop-track.md` sections 1, 2, 7, 9 and 12; `../design/DEV-PLAN.md` (P1-05, M8); `../PRD.md` sections 9 and 10 |

## Context

M8's exit asked for two things of an outside accountant: a review of our own books, and a review of the Singapore pack.
The founder settled that our own books are kept by the maintainers' agent. The two reviews protect different people:
- the first protects us, and one real business's record;
- the second protects a shop that files a GST return from the pack's figures.

## Decision

1. **M8's exit no longer needs an outside accountant.** Our own books are done when:
   - one full calendar month is entered from its papers;
   - the nightly reconciliation is clean and the history verifies;
   - a second reader, who did not enter them, recomputes the month's balances from the papers alone and gets the same
     figures; each difference is closed by a fix with a test that failed first, or by a pack change with its case;
   - the founder has read the month's statement and says it is the company's.
2. **The Singapore pack is checked against its source, not against an opinion.** Each rate, code, box and rounding rule
   in the pack quotes the tax authority's own words, with the page and the day it was read. Where the authority gives a
   worked example, the example is a case, with its figures as the answer.
3. **The PRD's promise to shops stays as it is.** Until a qualified accountant has reviewed the pack, we claim no
   compliance, and no shop is told to file from its figures alone. `pack.describe` and the return's report say:
   "Not reviewed by a qualified accountant. Check it before you file."
4. **A GST-registered shop's own accountant may be the first reviewer.** Their answers become cases. A shop that is not
   registered does not wait for this.
5. **What our own books prove, stated plainly:** one small business's record, by one agent, over one month. They do not
   prove the GST return: the simulated shop does that (section 9.2).

## What it costs

- **An error in our reading of a rule can pass our own checks.** Two readers of the same page may share a mistake. That
  is why point 3 stays, and why the notice is in the product and not only in the documents.
- **The founding offer to shops is narrower:** registered shops check their first return with their own accountant.

## Considered

- **Wait for an accountant:** the exit then depends on a person not yet found, and nothing in the code would change.
- **Drop the review altogether, the PRD's line included:** rejected. A wrong return costs the shop, not us.
- **A hosted model as the reviewer:** rejected. The company's papers do not leave the machine, and a model's agreement
  is not a qualified review.
