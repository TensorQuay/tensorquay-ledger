-- 0002: the tables of the record that the walking skeleton needs: events, accounts, items and their variants,
-- entries and their lines, balances.
--
-- Every table carries the business, every key begins with it, and a row points to another only within the same
-- business. Codes are kept as written and are unique whatever their case.

create table kernel.event (
  business_id      uuid not null references foundation.business (id),
  seq              bigint not null check (seq > 0),
  id               uuid not null default uuidv7(),
  command          text not null check (command ~ '^[a-z][a-z0-9_]*\.[a-z][a-z0-9_]*$'),
  inputs           jsonb not null,
  result           jsonb not null,
  actor_id         uuid not null,
  reason           text,
  source           jsonb,
  idempotency_key  text not null check (length(idempotency_key) between 1 and 200),
  correlation_id   text not null check (length(correlation_id) > 0),
  prev_hash        bytea,
  hash             bytea not null,
  recorded_at      timestamptz not null default clock_timestamp(),
  primary key (business_id, id),
  unique (business_id, seq),
  unique (business_id, idempotency_key),
  foreign key (business_id, actor_id) references foundation.actor (business_id, id)
    deferrable initially deferred,
  -- the first event of a business has nothing before it; every other one has
  check ((seq = 1) = (prev_hash is null))
);

create table kernel.account (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  kind              text not null check (kind in ('money', 'quantity', 'boundary')),
  code              text not null check (code ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$'),
  name              text not null check (length(btrim(name)) > 0),
  currency          text check (currency ~ '^[A-Z]{3}$'),
  allow_negative    boolean not null,
  created_event_id  uuid not null,
  primary key (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred,
  -- a money account holds one currency; the others hold none
  check ((kind = 'money') = (currency is not null))
);
create unique index account_code_key on kernel.account (business_id, upper(code));

create table kernel.item (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  code              text not null check (code ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$'),
  kind              text not null check (kind ~ '^[a-z][a-z0-9-]{0,30}$'),
  name              text not null check (length(btrim(name)) > 0),
  created_event_id  uuid not null,
  primary key (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);
create unique index item_code_key on kernel.item (business_id, upper(code));

-- The thing that is counted. Every item has at least one.
create table kernel.item_variant (
  business_id       uuid not null references foundation.business (id),
  id                uuid not null default uuidv7(),
  item_id           uuid not null,
  sku               text not null check (sku ~ '^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$'),
  created_event_id  uuid not null,
  primary key (business_id, id),
  foreign key (business_id, item_id) references kernel.item (business_id, id),
  foreign key (business_id, created_event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);
create unique index item_variant_sku_key on kernel.item_variant (business_id, upper(sku));

create table kernel.entry (
  business_id   uuid not null references foundation.business (id),
  id            uuid not null default uuidv7(),
  event_id      uuid not null,
  kind          text not null check (kind in ('money', 'quantity')),
  phase         text not null check (phase in ('posted', 'pending', 'void')),
  effective_at  timestamptz not null,
  primary key (business_id, id),
  foreign key (business_id, event_id) references kernel.event (business_id, id)
    deferrable initially deferred
);
create index entry_event_key on kernel.entry (business_id, event_id);

-- A line is either a count of a variant or an amount of money, never both and never nothing.
create table kernel.entry_line (
  business_id   uuid not null references foundation.business (id),
  entry_id      uuid not null,
  line_no       integer not null check (line_no > 0),
  account_id    uuid not null,
  variant_id    uuid,
  quantity      numeric(28, 4),
  amount_minor  bigint,
  currency      text check (currency ~ '^[A-Z]{3}$'),
  primary key (business_id, entry_id, line_no),
  foreign key (business_id, entry_id) references kernel.entry (business_id, id),
  foreign key (business_id, account_id) references kernel.account (business_id, id),
  foreign key (business_id, variant_id) references kernel.item_variant (business_id, id),
  check (
    (variant_id is not null and quantity is not null and quantity <> 0
       and amount_minor is null and currency is null)
    or
    (variant_id is null and quantity is null
       and amount_minor is not null and amount_minor <> 0 and currency is not null)
  )
);
create index entry_line_account_key on kernel.entry_line (business_id, account_id);

-- What each account holds, of each variant or in each currency. Kept by the posting function alone.
create table kernel.balance (
  business_id          uuid not null references foundation.business (id),
  account_id           uuid not null,
  variant_id           uuid,
  currency             text check (currency ~ '^[A-Z]{3}$'),
  quantity_posted      numeric(28, 4) not null default 0,
  amount_posted_minor  bigint not null default 0,
  version              bigint not null default 1 check (version > 0),
  updated_event_id     uuid not null,
  unique nulls not distinct (business_id, account_id, variant_id, currency),
  foreign key (business_id, account_id) references kernel.account (business_id, id),
  foreign key (business_id, variant_id) references kernel.item_variant (business_id, id),
  foreign key (business_id, updated_event_id) references kernel.event (business_id, id)
    deferrable initially deferred,
  -- a balance is of a variant or in a currency, exactly one of the two
  check ((variant_id is null) <> (currency is null)),
  check ((variant_id is not null) or quantity_posted = 0),
  check ((currency is not null) or amount_posted_minor = 0)
);
