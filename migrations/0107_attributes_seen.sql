-- A variant's attributes, by who reads them (milestone M8; after 0025 and 0058). A field of a variant may be of the class `internal`: its
-- values stand in kernel.item_variant.attributes, and whoever could read the variant read them all. The business's other fields are
-- read through views that give only the classes the session holds (0025); so are these from now on.

-- The attributes of a session's sight: without those whose field is of a class it doesn't hold, a retired field's among them. An attribute
-- that was never made a field is of no class.
create function kernel.attributes_seen(b uuid, attributes jsonb) returns jsonb
language sql stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select coalesce(pg_catalog.jsonb_object_agg(kv.key, kv.value), '{}'::jsonb)
    from pg_catalog.jsonb_each($2) kv
   where not exists (select 1 from foundation.field_def f
                      where f.business_id = $1 and f.record_type = 'variant' and f.name = kv.key
                        and not foundation.holds_class(f.field_class))
$$;

create view kernel.variant_attributes_seen with (security_barrier) as
  select v.business_id, v.id as variant_id, kernel.attributes_seen(v.business_id, v.attributes) as attributes
    from kernel.item_variant v
   where foundation.session_business_is(v.business_id);

-- the service role reads the values through the view alone: a read that forgets it fails, and tells nothing
revoke select on kernel.item_variant from ledger_app;
grant select (business_id, id, item_id, sku, barcode, status, created_event_id) on kernel.item_variant to ledger_app;
revoke all on function kernel.attributes_seen(uuid, jsonb) from public;
grant execute on function kernel.attributes_seen(uuid, jsonb) to ledger_app;
grant select on kernel.variant_attributes_seen to ledger_app;
