-- Merged duplicates are one person (found 20 December 2026; design m8-shop-track.md, section 19.6).
--
-- - A merge used to leave a chain: A merged into B, then B into C, left A pointing at B. Every lookup follows one
--   step (coalesce(merged_into_id, id)), so a new line naming A landed on B, a party already merged. From now on a
--   party merged in its turn takes the parties merged into it along: they point at the last survivor, so one step is
--   always enough. Chains already written are flattened here.
-- - A redaction blanked only the party named. Now it erases the person: the last survivor and every party merged
--   into it, named by any of their codes. Each is marked redacted, so each one's own erasure triggers run (personal
--   custom values, 0025; a module's, by its own trigger). The answer names the others.

-- a party merged in its turn takes its duplicates along
create function kernel.merge_takes_duplicates_along() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  update kernel.party p set merged_into_id = new.merged_into_id
   where p.business_id = new.business_id and p.merged_into_id = new.id;
  return null;
end;
$$;
create trigger party_merge_takes_duplicates_along after update of merged_into_id on kernel.party
  for each row when (old.merged_into_id is null and new.merged_into_id is not null)
  execute function kernel.merge_takes_duplicates_along();

-- chains written before this migration: each step moves a duplicate one party on, until none points at a merged one
do $$
declare
  n integer;
begin
  loop
    update kernel.party p set merged_into_id = q.merged_into_id
      from kernel.party q
     where q.business_id = p.business_id and q.id = p.merged_into_id and q.merged_into_id is not null;
    get diagnostics n = row_count;
    exit when n = 0;
  end loop;
end;
$$;

-- erasing a person erases every party that is that person
create or replace function kernel.redact_party(code text) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  pid uuid;
  pcode text;
  root uuid;
  ids uuid[];
  others jsonb;
  n integer;
begin
  select p.id, p.code, coalesce(p.merged_into_id, p.id) into pid, pcode, root from kernel.party p
   where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(code);
  if pid is null then
    perform kernel.invalid(pg_catalog.format('the party %s does not exist', code));
  end if;
  -- the person's parties, locked in a fixed order: the last survivor and every party merged into it
  select pg_catalog.array_agg(p.id order by p.id) into ids from (
    select p.id from kernel.party p
     where p.business_id = b and (p.id = root or p.merged_into_id = root)
     order by p.id for update) p;
  select coalesce(pg_catalog.jsonb_agg(p.code order by p.code), '[]'::jsonb) into others from kernel.party p
   where p.business_id = b and p.id = any (ids) and p.id <> pid;
  perform pg_catalog.set_config('ledger.redacting', 'yes', true);
  update kernel.party_version v set name = '[redacted]', phone = null, email = null
   where v.business_id = b and v.party_id = any (ids);
  get diagnostics n = row_count;
  perform pg_catalog.set_config('ledger.redacting', '', true);
  update kernel.party p set redacted_at = coalesce(p.redacted_at, pg_catalog.clock_timestamp())
   where p.business_id = b and p.id = any (ids);
  return pg_catalog.jsonb_build_object('kind', 'party', 'id', pid, 'code', pcode, 'redacted', true, 'versions', n,
    'merged', others);
end;
$$;
