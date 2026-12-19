-- The second module's second migration (M8, task 2c): applied after its first.
create table mod_beta.seen (
  business_id  uuid not null references foundation.business (id),
  last         bigint not null default 0,
  primary key (business_id)
);
