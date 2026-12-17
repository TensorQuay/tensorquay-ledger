-- M6, task 6: a refusal is kept under its key (design m6-foundation-exit.md, "Task 6 in detail"; F-CM-3, EVT-003,
-- GAT-021). Found by W1-012: a file applied again recorded sales its first run had refused, because by then the stock
-- had come in. A command refused by a rule or an invariant is kept under its key; the same request again gets the same
-- refusal. It is the service's bookkeeping, outside the chain: a refusal is not a fact of the business.

create table control.refused_key (
  business_id     uuid not null references foundation.business (id),
  key             text not null check (key <> ''),
  command         text not null,
  inputs_digest   text not null,
  actor           text not null,
  refusal         jsonb not null check (jsonb_typeof(refusal) = 'object'),
  refused_at      timestamptz not null default clock_timestamp(),
  primary key (business_id, key)
);

-- Keep a refusal; a second refusal under the key (two at once) keeps the first.
create function control.keep_refusal(d jsonb) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.refused_key (business_id, key, command, inputs_digest, actor, refusal)
  values (foundation.current_business(), d ->> 'key', d ->> 'command', d ->> 'inputs_digest', d ->> 'actor',
          d -> 'refusal')
  on conflict (business_id, key) do nothing
$$;

-- The refusal kept under a key, if there is one.
create function control.refusal_of(key text) returns jsonb
language sql
stable
security definer
set search_path = pg_catalog, pg_temp
as $$
  select pg_catalog.jsonb_build_object('command', r.command, 'inputs_digest', r.inputs_digest, 'actor', r.actor,
                                       'refusal', r.refusal)
    from control.refused_key r
   where r.business_id = foundation.current_business() and r.key = refusal_of.key
$$;

grant execute on function control.keep_refusal(jsonb) to ledger_app;
grant execute on function control.refusal_of(text) to ledger_app;
