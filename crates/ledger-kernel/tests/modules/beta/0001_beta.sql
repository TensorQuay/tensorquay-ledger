-- A second test module (M8, task 2c): its schema and a job kind.
create schema mod_beta;
insert into control.job_kind (business_id, kind, owner) select b.id, 'beta.watch', 'beta' from foundation.business b;
