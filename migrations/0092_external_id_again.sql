-- An outside id that was mapped to the wrong record can be mapped anew (milestone M8; design m8-shop-track.md, section 31). It was once
-- and for good: a platform's article answered with the wrong size sold the wrong size for ever. Who means it says `replace`. What was
-- booked by the old answer stays; the answer and its event say what it was.
-- 0005's, with that alone changed.
create or replace function kernel.map_external_id(mapping jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  ev uuid := kernel.current_event_id();
  rtype text := mapping ->> 'type';
  rcode text := mapping ->> 'code';
  rid uuid;
  found_code text;
  there kernel.external_id;
begin
  if rtype = 'variant' then
    select v.id, v.sku into rid, found_code from kernel.item_variant v where v.business_id = b and pg_catalog.upper(v.sku) = pg_catalog.upper(rcode);
  elsif rtype = 'item' then
    select i.id, i.code into rid, found_code from kernel.item i where i.business_id = b and pg_catalog.upper(i.code) = pg_catalog.upper(rcode);
  elsif rtype = 'party' then
    select p.id, p.code into rid, found_code from kernel.party p where p.business_id = b and pg_catalog.upper(p.code) = pg_catalog.upper(rcode);
  elsif rtype = 'account' then
    select a.id, a.code into rid, found_code from kernel.account a where a.business_id = b and pg_catalog.upper(a.code) = pg_catalog.upper(rcode);
  else
    perform kernel.invalid(pg_catalog.format('%s is not a type of record an outside id can map to', coalesce(rtype, 'nothing')));
  end if;
  if rid is null then
    perform kernel.invalid(pg_catalog.format('the %s %s does not exist', rtype, rcode));
  end if;
  select * into there from kernel.external_id x
   where x.business_id = b and x.source = mapping ->> 'source' and x.external_id = mapping ->> 'external_id'
   for update;
  if found then
    if there.record_type = rtype and there.record_id = rid then
      return pg_catalog.jsonb_build_object('source', there.source, 'external_id', there.external_id,
        'type', rtype, 'code', found_code, 'already', true);
    end if;
    -- a wrong answer put right: what was booked by it stays, and the event says what it was
    if coalesce((mapping ->> 'replace')::boolean, false) then
      if there.record_type <> rtype then
        perform kernel.refuse('externalid.other-kind',
          pg_catalog.jsonb_build_object('source', there.source, 'external_id', there.external_id, 'type', there.record_type),
          pg_catalog.format('%s %s is the id of the %s %s: an answer is put right by one of the same kind', there.source, there.external_id,
            there.record_type, there.record_code));
      end if;
      update kernel.external_id x
         set record_type = rtype, record_id = rid, record_code = found_code, created_event_id = ev
       where x.business_id = b and x.source = there.source and x.external_id = there.external_id;
      return pg_catalog.jsonb_build_object('source', there.source, 'external_id', there.external_id,
        'type', rtype, 'code', found_code, 'already', false,
        'was', pg_catalog.jsonb_build_object('type', there.record_type, 'code', there.record_code));
    end if;
    perform kernel.conflict('externalid.map-once',
      pg_catalog.jsonb_build_object('source', there.source, 'external_id', there.external_id,
        'mapped_to', there.record_code, 'type', there.record_type),
      pg_catalog.format('%s %s already maps to the %s %s. If that is wrong, replace it: later files then take the new one, and what was booked stays', there.source, there.external_id,
        there.record_type, there.record_code));
  end if;
  begin
    insert into kernel.external_id (business_id, source, external_id, record_type, record_id, record_code, created_event_id)
    values (b, mapping ->> 'source', mapping ->> 'external_id', rtype, rid, found_code, ev);
  exception when check_violation then
    perform kernel.invalid('the outside id is not well formed');
  end;
  return pg_catalog.jsonb_build_object('source', mapping ->> 'source', 'external_id', mapping ->> 'external_id',
    'type', rtype, 'code', found_code, 'already', false);
end;
$$;
