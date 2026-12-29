#!/usr/bin/env python3
"""The end-to-end run: a shop's whole life through `tql`, from the first account to the last balance, against
sums worked out by hand. `scripts/end-to-end` makes the shop, starts this and takes the shop down again; start
it from there."""
import inspect
import json
import os
import sys
import traceback

import accounts_and_documents
import another_business
import approvals_and_rules
import erased_and_the_books
import nights_and_damage
import packs_and_files
import people_and_roles
import the_agents
import the_gst_return
import the_install
import the_manual
import the_shop
import the_upgrade
from harness import AnswerKey

# The order matters: each builds on what those before it left in the shop, and the last one looks at the books
# of all of them.
EVERYWHERE, ON_AN_INSTALL = True, False
STEPS = [
    (accounts_and_documents.the_first_journals, EVERYWHERE),
    (accounts_and_documents.people_holds_and_history, EVERYWHERE),
    (people_and_roles.units_people_and_reach, EVERYWHERE),
    (approvals_and_rules.previews_approvals_and_files, EVERYWHERE),
    (approvals_and_rules.fields_rules_and_calculations, EVERYWHERE),
    (nights_and_damage.the_nights_jobs, EVERYWHERE),
    (packs_and_files.packs_files_and_reports, EVERYWHERE),
    (the_shop.a_shops_work, EVERYWHERE),
    (the_agents.agents_sell, EVERYWHERE),
    (people_and_roles.what_a_group_holds, EVERYWHERE),
    (people_and_roles.a_limit_in_money, EVERYWHERE),
    (people_and_roles.whose_events, EVERYWHERE),
    (people_and_roles.each_shop_its_own_limit, EVERYWHERE),
    (approvals_and_rules.two_rules_and_a_stopped_agent, EVERYWHERE),
    (approvals_and_rules.what_runs_out_and_fails, EVERYWHERE),
    (nights_and_damage.changed_behind_its_back, EVERYWHERE),
    (nights_and_damage.what_the_service_may_not, EVERYWHERE),
    (people_and_roles.who_gets_in, EVERYWHERE),
    (packs_and_files.sign_in_links_and_packs_that_go, EVERYWHERE),
    (another_business.a_second_business, EVERYWHERE),
    (nights_and_damage.killed_at_work, EVERYWHERE),
    (the_install.over_https, ON_AN_INSTALL),
    (the_install.the_approval_page, ON_AN_INSTALL),
    (the_install.pages_to_print, ON_AN_INSTALL),
    (the_install.backup_and_restore, ON_AN_INSTALL),
    (another_business.a_new_shop, EVERYWHERE),
    (the_gst_return.a_quarters_return, EVERYWHERE),
    (the_manual.a_shops_first_day, EVERYWHERE),
    (the_manual.an_online_shops_first_days, EVERYWHERE),
    (people_and_roles.nothing_personal_is_shown, EVERYWHERE),
    (erased_and_the_books.erased_means_erased, EVERYWHERE),
    (erased_and_the_books.the_books, EVERYWHERE),
]

# A shop's first days on an older version, and that shop on this one.
UPGRADE = [
    accounts_and_documents.the_first_journals,
    accounts_and_documents.people_holds_and_history,
    the_upgrade.from_an_older_version,
]


# How many checks a whole run has. A step that ends early, or a loop over nothing, has fewer, and every one of them
# holds: so the number is known here. Whoever adds a check raises it.
EXPECTED = {"practice": 683, "install": 718, "upgrade": 57}


def every_step_is_listed():
    """A function that takes a shop and its sums is a step, and a step that isn't listed would be checked by nobody."""
    listed = {step for step, _ in STEPS} | set(UPGRADE)
    here = os.path.dirname(os.path.abspath(__file__))
    for module in list(sys.modules.values()):
        if os.path.dirname(os.path.abspath(getattr(module, "__file__", None) or "/")) != here:
            continue
        for name, found in inspect.getmembers(module, inspect.isfunction):
            if list(inspect.signature(found).parameters) == ["shop", "sums"] and found not in listed:
                raise SystemExit(f"{module.__name__}.{name} takes a shop and its sums, and is not in STEPS")


def not_used(shop):
    """The commands and reads that were never used with success: said, so that nobody takes them for tried."""
    registry = shop.registry()
    names = [info["name"] for kind in ("commands", "reads") for info in registry[kind]]
    used = set(shop.rows("select distinct command from kernel.event")) | shop.also
    used |= {name for name, codes in shop.used.items() if 0 in codes}
    return len(names), [name for name in names if name not in used]


def run(shop, kind):
    """Every step of one kind of run on this shop; whether all of its checks were made and hold."""
    every_step_is_listed()
    sums = AnswerKey()
    if kind == "upgrade":
        steps = UPGRADE
    else:
        steps = [step for step, everywhere in STEPS if everywhere or kind == "install"]
    for step in steps:
        try:
            step(shop, sums)
        except Exception:
            # what comes after it may lean on it, and is tried all the same
            shop.broke(f"{step.__name__} didn't run to its end", traceback.format_exc())

    if kind != "upgrade":
        count, missing = not_used(shop)
        said = " ".join(missing) or "none"
        print(f"\nused with success: {count - len(missing)} of {count} commands and reads; not yet: {said}")
    failed = [words for _, words, holds, _ in shop.steps if not holds]
    print(f"\n{len(shop.steps) - len(failed)} of {len(shop.steps)} checks hold")
    if shop.trouble:
        print(f"{len(shop.trouble)} times something else went wrong: " + "; ".join(shop.trouble))
    if shop.left_out:
        print(f"{len(shop.left_out)} more were not run, and are not among them")
    made = len(shop.steps) + len(shop.left_out)
    if made != EXPECTED[kind] and shop.trouble:
        print(f"a whole run has {EXPECTED[kind]} checks, and this one {made}: what went wrong ended a step early")
    elif made != EXPECTED[kind]:
        print(f"but a whole run has {EXPECTED[kind]}, and this one {made}: EXPECTED in verification/end-to-end/run.py")
    return not failed and not shop.trouble and made == EXPECTED[kind]


def write(report, shops):
    """Every check of these shops as JSON, with what was seen where one doesn't hold."""
    used = {}
    for shop in shops:
        for name, codes in shop.used.items():
            used.setdefault(name, set()).update(codes)
    with open(report, "w") as file:
        whole = {
            "steps": [step for shop in shops for step in shop.steps],
            "not_run": [words for shop in shops for words in shop.left_out],
            "went_wrong": [words for shop in shops for words in shop.trouble],
            "used": {name: sorted(codes) for name, codes in used.items()},
        }
        json.dump(whole, file, indent=1)
