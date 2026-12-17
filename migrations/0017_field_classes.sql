-- 0017: field classes and the access log (milestone M3, task 7; docs/design/m3-access-structure.md, section 5.4).
--
-- A party's name, phone and email are of class personal. A role holds a class by a permission class:<name>; group:*
-- holds every class. The service role can no longer read those columns of kernel.party_version: it reads
-- kernel.party_version_seen, which gives them only to a session that holds personal. A read that returns a personal
-- value is logged: who, which record, which classes, when (ACC-021).

alter table control.permission drop constraint permission_resource_check;
alter table control.permission add constraint permission_resource_check check (
  resource ~ '^((command|read):[a-z]+(\.[a-z_]+)+|group:([a-z-]+|\*)|class:(public|internal|personal|cost))$');

create or replace function control.ship_roles(b uuid) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.role (business_id, code, name, for_kind, origin) values
    (b, 'owner', 'Owner', 'person', 'core'),
    (b, 'manager', 'Manager', 'person', 'core'),
    (b, 'staff', 'Staff', 'person', 'core'),
    (b, 'accountant', 'Accountant', 'person', 'core'),
    (b, 'assistant-agent', 'Assistant agent', 'agent', 'core'),
    (b, 'back-office-agent', 'Back-office agent', 'agent', 'core'),
    (b, 'job', 'The job worker', 'job', 'core');
  insert into control.permission (business_id, role_code, resource, scope_kind, allowed_inputs) values
    (b, 'owner', 'group:*', 'all', null),
    (b, 'manager', 'group:master-data', 'unit', null),
    (b, 'manager', 'group:master-data-read', 'unit', null),
    (b, 'manager', 'group:journal', 'unit', null),
    (b, 'manager', 'group:journal-read', 'unit', null),
    (b, 'manager', 'group:self', 'all', null),
    (b, 'staff', 'group:master-data-read', 'unit', null),
    (b, 'staff', 'command:party.add', 'unit', '{"roles": ["customer"]}'),
    (b, 'staff', 'group:self', 'all', null),
    (b, 'accountant', 'group:master-data-read', 'all', null),
    (b, 'accountant', 'group:journal-read', 'all', null),
    (b, 'accountant', 'group:audit', 'all', null),
    (b, 'accountant', 'group:self', 'all', null),
    (b, 'assistant-agent', 'group:master-data-read', 'unit', null),
    (b, 'assistant-agent', 'command:party.add', 'unit', '{"roles": ["customer"]}'),
    (b, 'assistant-agent', 'group:self', 'all', null),
    (b, 'back-office-agent', 'group:master-data', 'unit', null),
    (b, 'back-office-agent', 'group:master-data-read', 'unit', null),
    (b, 'back-office-agent', 'group:journal', 'unit', null),
    (b, 'back-office-agent', 'group:journal-read', 'unit', null),
    (b, 'back-office-agent', 'group:self', 'all', null),
    (b, 'job', 'command:hold.void', 'all', null),
    -- field classes (M3, task 7): who sees a personal field or a cost; the owner holds every class through group:*
    (b, 'manager', 'class:personal', 'all', null),
    (b, 'manager', 'class:cost', 'all', null),
    (b, 'staff', 'class:personal', 'all', null),
    (b, 'accountant', 'class:cost', 'all', null),
    (b, 'assistant-agent', 'class:personal', 'all', null),
    (b, 'back-office-agent', 'class:personal', 'all', null),
    (b, 'back-office-agent', 'class:cost', 'all', null);
$$;

-- the starter roles that exist already
insert into control.permission (business_id, role_code, resource, scope_kind)
select r.business_id, x.role_code, x.resource, 'all'
  from control.role r
  join (values ('manager', 'class:personal'), ('manager', 'class:cost'), ('staff', 'class:personal'),
               ('accountant', 'class:cost'), ('assistant-agent', 'class:personal'),
               ('back-office-agent', 'class:personal'), ('back-office-agent', 'class:cost')) x (role_code, resource)
    on x.role_code = r.code and r.origin = 'core'
on conflict do nothing;

-- whether the session holds a class: public always, the others as the gate set them for this transaction
create function foundation.holds_class(class text) returns boolean
language sql stable
set search_path = pg_catalog, pg_temp
as $$
  select class = 'public'
      or class = any(pg_catalog.string_to_array(coalesce(pg_catalog.current_setting('ledger.classes', true), ''), ','))
$$;

-- the personal columns are no longer the service role's to read
revoke select on kernel.party_version from ledger_app;
grant select (business_id, party_id, version, valid_from, created_event_id, superseded_by_event_id)
  on kernel.party_version to ledger_app;

-- what the service role reads instead: owned by the owner, so it may read the columns, and gives them only to a
-- session that holds personal
create view kernel.party_version_seen with (security_barrier) as
  select business_id, party_id, version,
         case when foundation.holds_class('personal') then name end as name,
         case when foundation.holds_class('personal') then phone end as phone,
         case when foundation.holds_class('personal') then email end as email,
         valid_from, created_event_id, superseded_by_event_id
    from kernel.party_version;

-- a read of personal data, by the session's actor
create function control.log_read(subject text, classes text) returns void
language sql
security definer
set search_path = pg_catalog, pg_temp
as $$
  insert into control.access_log (business_id, actor_id, what, subject, field_classes)
  values (foundation.current_business(), nullif(pg_catalog.current_setting('ledger.actor_id', true), '')::uuid,
          'read-personal', subject, classes)
$$;

grant select on kernel.party_version_seen to ledger_app;
grant execute on function foundation.holds_class(text) to ledger_app;
grant execute on function control.log_read(text, text) to ledger_app;
