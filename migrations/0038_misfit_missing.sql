-- M7, task 3: a missing key or value of a rate row is a misfit (found by a pack whose row did not fit its own table,
-- PCK-017). control.misfit compared a missing value with SQL's null, which is neither true nor false, and so answered
-- "it fits": a row with the right number of keys but another name for one of them was stored, its key empty.
-- As 0028's, with the missing value looked at first.
create or replace function control.misfit(kind text, v jsonb) returns text
language plpgsql
set search_path = pg_catalog, pg_temp
as $$
begin
  if v is null or pg_catalog.jsonb_typeof(v) = 'null' then
    return 'is missing';
  end if;
  if pg_catalog.jsonb_typeof(v) <> 'string' or pg_catalog.btrim(v #>> '{}') = '' then
    return 'is written as text';
  end if;
  if kind = 'number' and (v #>> '{}') !~ '^-?[0-9]+(\.[0-9]+)?$' then
    return pg_catalog.format('takes a number, not %s', v #>> '{}');
  end if;
  if kind = 'date' then
    begin
      perform (v #>> '{}')::date;
    exception when others then
      return pg_catalog.format('takes a day written YYYY-MM-DD, not %s', v #>> '{}');
    end;
  end if;
  return null;
end;
$$;
