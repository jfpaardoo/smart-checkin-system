-- V18: Ensure standard application roles (EMPLOYEE, HR_MANAGER) exist in authorities on fresh databases

INSERT INTO authorities (id, authority)
SELECT nextval('entity_sequence'), 'EMPLOYEE'
WHERE NOT EXISTS (SELECT 1 FROM authorities WHERE authority = 'EMPLOYEE');

INSERT INTO authorities (id, authority)
SELECT nextval('entity_sequence'), 'HR_MANAGER'
WHERE NOT EXISTS (SELECT 1 FROM authorities WHERE authority = 'HR_MANAGER');
