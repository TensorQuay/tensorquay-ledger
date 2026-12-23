-- Before an erased customer's notes and evidence are blanked, the core is told what they said, so that it blanks them
-- wherever else they stand: in a request, a follow-up, a task (milestone M8, with the core's 0080). The trigger's name comes
-- before party_redacts_customer's, and so does its turn.
create function mod_customers.erased_words() returns trigger
language plpgsql
security definer
set search_path = pg_catalog, pg_temp
as $$
begin
  perform control.also_known_by(array(
    select n.body from mod_customers.note n
     where n.business_id = new.business_id and n.party_id = new.id and n.body is not null
    union select c.evidence from mod_customers.consent c
     where c.business_id = new.business_id and c.party_id = new.id and c.evidence is not null));
  return null;
end;
$$;
revoke all on function mod_customers.erased_words() from public;
create trigger party_names_customer_words after update of redacted_at on kernel.party
  for each row when (old.redacted_at is null and new.redacted_at is not null)
  execute function mod_customers.erased_words();
