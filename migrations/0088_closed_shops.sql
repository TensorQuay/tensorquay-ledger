-- A shop closes empty, and stays so (milestone M8). Until now a unit closed with goods in it kept them for ever: nothing in a
-- closed unit may be moved or written off. Goods could still be moved into it, from another shop or by taking back an earlier
-- paper, as only the unit of the paper was asked and not the unit of each location in it.
--
-- - kernel.lines_keep_units_open: no new line touches a location of a closed unit, whoever's the paper is. No lock
--   of its own: the gate writes one command of a business at a time, so a close never stands between a posting's look and its end.
-- - kernel.close_unit (0011's): refused while a location of the unit holds goods, or a hold touches one, also under another
--   unit's paper. A module that knows more of a unit asks it of the unit's row (the stock module: open counts, transfers).
--   The answer says how many invoices of the unit are not paid yet, and how many requests wait that would land there.

create function kernel.lines_keep_units_open() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
declare
  the_unit record;
  location text;
begin
  for the_unit in
    select u.id, u.business_id, u.code, u.status from foundation.org_unit u
     where (u.business_id, u.id) in (select a.business_id, a.org_unit_id
                                       from new_lines l
                                       join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
                                      where l.variant_id is not null and a.org_unit_id is not null)
     order by u.id
  loop
    if the_unit.status = 'closed' then
      select pg_catalog.min(a.code) into location from new_lines l
        join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
       where a.business_id = the_unit.business_id and a.org_unit_id = the_unit.id;
      perform kernel.refuse('unit.closed', pg_catalog.jsonb_build_object('unit', the_unit.code, 'account', location),
        pg_catalog.format('the unit %s is closed: nothing goes into or out of its location %s', the_unit.code, location));
    end if;
  end loop;
  return null;
end;
$$;
revoke all on function kernel.lines_keep_units_open() from public;
create trigger entry_lines_keep_units_open after insert on kernel.entry_line
  referencing new table as new_lines for each statement execute function kernel.lines_keep_units_open();

create or replace function kernel.close_unit(unit jsonb) returns jsonb
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
#variable_conflict use_variable
declare
  b uuid := foundation.current_business();
  closing record;
  open_children integer;
  open_documents integer;
  goods record;
  unpaid integer;
  waiting integer;
begin
  select u.* into closing from foundation.org_unit u
   where u.business_id = b and u.code = pg_catalog.upper(unit ->> 'unit') for update;
  if not found then
    perform kernel.invalid(pg_catalog.format('the unit %s does not exist', unit ->> 'unit'));
  end if;
  if closing.parent_id is null then
    perform kernel.refuse('unit.root', pg_catalog.jsonb_build_object('unit', closing.code),
      pg_catalog.format('%s is the root: it is never moved or closed', closing.code));
  end if;
  if closing.status = 'closed' then
    return pg_catalog.jsonb_build_object('kind', 'unit', 'id', closing.id, 'code', closing.code, 'status', 'closed');
  end if;
  select pg_catalog.count(*) into open_children from foundation.org_unit c
   where c.business_id = b and c.parent_id = closing.id and c.status = 'open';
  if open_children > 0 then
    perform kernel.refuse('unit.open-children', pg_catalog.jsonb_build_object('unit', closing.code, 'open_units', open_children),
      pg_catalog.format('%s has %s open units under it: close them first', closing.code, open_children));
  end if;
  -- a hold not yet resolved, in the unit or on one of its locations
  select pg_catalog.count(distinct e.document_id) into open_documents from kernel.entry e
   where e.business_id = b and e.phase = 'pending'
     and not exists (select 1 from kernel.entry r where r.business_id = b and r.resolves_entry_id = e.id)
     and (e.org_unit_id = closing.id
          or exists (select 1 from kernel.entry_line l
                       join kernel.account a on a.business_id = l.business_id and a.id = l.account_id
                      where l.business_id = b and l.entry_id = e.id and a.org_unit_id = closing.id));
  if open_documents > 0 then
    perform kernel.refuse('unit.open-documents',
      pg_catalog.jsonb_build_object('unit', closing.code, 'open_documents', open_documents),
      pg_catalog.format('%s has %s open documents: resolve them first', closing.code, open_documents));
  end if;
  -- goods, more or less than none; the first five by name
  select pg_catalog.count(*) as n, coalesce(pg_catalog.bool_or(h.quantity < 0), false) as short,
         pg_catalog.string_agg(pg_catalog.format('%s of %s at %s', pg_catalog.trim_scale(h.quantity), h.sku, h.location), ', '
                               order by h.location, h.sku) filter (where h.place <= 5) as words
    into goods
    from (select a.code as location, v.sku, pg_catalog.sum(k.quantity_posted) as quantity,
                 pg_catalog.row_number() over (order by a.code, v.sku) as place
            from kernel.balance k
            join kernel.account a on a.business_id = k.business_id and a.id = k.account_id
            join kernel.item_variant v on v.business_id = k.business_id and v.id = k.variant_id
           where k.business_id = b and a.org_unit_id = closing.id
           group by a.code, v.sku having pg_catalog.sum(k.quantity_posted) <> 0) h;
  if goods.n > 0 then
    perform kernel.refuse('unit.goods', pg_catalog.jsonb_build_object('unit', closing.code, 'goods', goods.n),
      pg_catalog.format('%s still holds goods: %s%s; move them to another shop or write them off first%s', closing.code,
                        goods.words, case when goods.n > 5 then pg_catalog.format(' and %s more', goods.n - 5) else '' end,
                        case when goods.short then '; where there is less than none, receive what is missing or count the place' else '' end));
  end if;
  update foundation.org_unit u set status = 'closed' where u.business_id = b and u.id = closing.id;
  perform kernel.raise_access_epoch();
  -- it closes all the same: its customers have their days to pay
  select pg_catalog.count(*) into unpaid from kernel.document d
   where d.business_id = b and d.org_unit_id = closing.id and d.doc_type = 'invoice' and d.status in ('issued', 'part_paid');
  -- and who asked for something there hears that it can't be done any more
  select pg_catalog.count(*) into waiting from control.pending_command p
   where p.business_id = b and p.status = 'pending' and p.expires_at > pg_catalog.clock_timestamp()
     and closing.id::text = any (p.units);
  return pg_catalog.jsonb_strip_nulls(pg_catalog.jsonb_build_object('kind', 'unit', 'id', closing.id, 'code', closing.code,
    'status', 'closed', 'unpaid_invoices', case when unpaid > 0 then unpaid end,
    'waiting_requests', case when waiting > 0 then waiting end));
end;
$$;
