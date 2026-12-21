export const accountRoles = [
  { value: "user", label: "Operator" },
  { value: "admin", label: "Administrator" },
];

export function accountRoleLabel(value) {
  return accountRoles.find((role) => role.value === value)?.label ?? value;
}
