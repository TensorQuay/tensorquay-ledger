-- 0081: an erasure says who else has the same phone or e-mail (milestone M8). A shop has customers recorded twice, by a file and
-- at the counter, under two codes. Erasing one leaves the other, and what both have stays in the notes, as it is the other's
-- too. That is right by the rule; now it is said. And an address with "Marina" or "Mayflower" in it is no date.

-- Whether a personal field written as text can name a person by itself: an @ or five digits in it, and neither a day nor an
-- amount as people write them. A city, a day, a size are shared by many.
create or replace function control.may_name_alone(value text) returns boolean
language sql immutable
set search_path = pg_catalog, pg_temp
as $$
  select (value ~ '@' or pg_catalog.length(pg_catalog.regexp_replace(value, '[^0-9]', '', 'g')) >= 5)
     -- 2026-12-01, 1/12/2026, 20261201, 01122026, with a time or without
     and value !~ '^\s*[0-9]{4}[-/. ][0-9]{1,2}[-/. ][0-9]{1,2}([T ].*)?\s*$'
     and value !~ '^\s*[0-9]{1,2}[-/. ][0-9]{1,2}[-/. ]([0-9]{2}|[0-9]{4})([T ].*)?\s*$'
     and value !~ '^\s*(19|20)[0-9]{2}(0[1-9]|1[0-2])(0[1-9]|[12][0-9]|3[01])\s*$'
     and value !~ '^\s*(0[1-9]|[12][0-9]|3[01])(0[1-9]|1[0-2])(19|20)[0-9]{2}\s*$'
     -- 1 December 2026, Dec 1, 2026, 2026 Dec 1: the name of a month, whole or short, with a year beside it. Marina Boulevard
     -- 018956 is no day in March, nor is may.2001@example.com one in May
     and (value ~ '@' or value !~* '\m(jan(uary)?|feb(ruary)?|mar(ch)?|apr(il)?|may|june?|july?|aug(ust)?|sept?(ember)?|oct(ober)?|nov(ember)?|dec(ember)?)\M.{0,8}\m[0-9]{4}\M|\m[0-9]{4}\M.{0,3}\m(jan(uary)?|feb(ruary)?|mar(ch)?|apr(il)?|may|june?|july?|aug(ust)?|sept?(ember)?|oct(ober)?|nov(ember)?|dec(ember)?)\M')
     -- 12500, 12,500.00, S$12,500.00, SGD 12500: a number of up to seven digits alone may be an amount
     and value !~* '^\s*[+-]?\s*([a-z]{0,3}\s*[$€£¥]|[a-z]{3}\s)?\s*[+-]?[0-9]{1,3}([, ][0-9]{3})+([.][0-9]+)?\s*([a-z]{3})?\s*$'
     and value !~* '^\s*[+-]?\s*([a-z]{0,3}\s*[$€£¥]|[a-z]{3}\s)\s*[0-9]+([.,][0-9]+)?\s*$'
     and value !~* '^\s*[+-]?[0-9]+[.,][0-9]+\s*([a-z]{3})?\s*$'
     and value !~ '^\s*[+-]?[0-9]{1,7}\s*$'
$$;

-- Which of these values a party other than these holds too, and which party, in any version: a phone by its digits, any other
-- text whatever its case, as a phone, an e-mail or a personal field. A party that is erased holds nothing any more: its values
-- are gone.
create function control.others_holding(b uuid, ids uuid[], given text[]) returns table (value text, party_id uuid)
language sql stable
set search_path = pg_catalog, pg_temp
as $$
  with hint as (
    -- quick, and finds more, never less: the digits with anything between them, any other text as it is
    select pg_catalog.string_agg(coalesce(
             pg_catalog.array_to_string(pg_catalog.regexp_split_to_array(control.phone_digits(g), ''), '[^0-9]*'),
             pg_catalog.regexp_replace(pg_catalog.btrim(g), '([^[:alnum:]])', '\\\1', 'g')), '|') as p
      from pg_catalog.unnest(given) g
  ), others as (
    select p.id from kernel.party p where p.business_id = b and p.id <> all (ids)
  ), held as materialized (
    select v.phone as x, o.id from kernel.party_version v join others o on o.id = v.party_id
     where v.business_id = b and v.phone ~ (select p from hint)
    union select v.email, o.id from kernel.party_version v join others o on o.id = v.party_id
     where v.business_id = b and v.email ~* (select p from hint)
    union select f.value, o.id from kernel.record_custom_personal c join others o on o.id = c.record_id
      cross join lateral pg_catalog.jsonb_each_text(c.custom) f
     where c.business_id = b and c.kind = 'party' and f.value ~* (select p from hint)
  )
  select distinct g, h.id from pg_catalog.unnest(given) g
    join held h on pg_catalog.lower(pg_catalog.btrim(h.x)) = pg_catalog.lower(pg_catalog.btrim(g))
                or control.phone_digits(h.x) = control.phone_digits(g)
$$;

-- Of these values, those that a party other than these holds too.
create or replace function control.held_by_others(b uuid, ids uuid[], given text[]) returns text[]
language sql stable
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.array_agg(distinct o.value), '{}') from control.others_holding(b, ids, given) o
$$;

-- The other parties that have a phone or an e-mail of this one, each by the code it goes by now: [{code, phone, email}]. Asked
-- before the erasure, by its command: afterwards nothing is left to compare.
create function kernel.same_contact(code text) returns jsonb
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  with one as (
    select p.business_id as b, coalesce(p.merged_into_id, p.id) as root from kernel.party p
     where p.business_id = foundation.current_business() and pg_catalog.upper(p.code) = pg_catalog.upper($1)
  ), own as (
    select one.b, pg_catalog.array_agg(p.id) as ids from one
      join kernel.party p on p.business_id = one.b and (p.id = one.root or p.merged_into_id = one.root) group by one.b
  ), had as (
    select own.b, own.ids, coalesce(pg_catalog.array_agg(distinct v.phone) filter (where v.phone is not null), '{}') as phones,
           coalesce(pg_catalog.array_agg(distinct v.email) filter (where v.email is not null), '{}') as emails
      from own join kernel.party_version v on v.business_id = own.b and v.party_id = any (own.ids) group by own.b, own.ids
  ), others as (
    select had.b, o.party_id, true as phone, false as email from had, control.others_holding(had.b, had.ids, had.phones) o
    union all
    select had.b, o.party_id, false, true from had, control.others_holding(had.b, had.ids, had.emails) o
  ), called as (
    select q.code, pg_catalog.bool_or(o.phone) as phone, pg_catalog.bool_or(o.email) as email from others o
      join kernel.party p on p.business_id = o.b and p.id = o.party_id
      join kernel.party q on q.business_id = o.b and q.id = coalesce(p.merged_into_id, p.id)
     group by q.code
  )
  select coalesce(pg_catalog.jsonb_agg(pg_catalog.jsonb_build_object('code', c.code, 'phone', c.phone, 'email', c.email)
                                       order by c.code), '[]'::jsonb) from called c
$$;

revoke all on function control.others_holding(uuid, uuid[], text[]), kernel.same_contact(text) from public;
grant execute on function kernel.same_contact(text) to ledger_app;
