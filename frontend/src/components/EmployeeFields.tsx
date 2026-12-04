import {
  EMPLOYMENT_TYPE_LABEL,
  ID_TYPE_LABEL,
  idTypesFor,
  STATUS_LABEL,
  type IdType,
  type EmployeeForm,
  type EmployeeStatus,
  type EmploymentType,
} from '../lib/employees';
import { region } from '../lib/region';
import { COUNTRIES } from '../lib/countries';

/** Shared between the create form on the list page and the edit form on the profile. */
export default function EmployeeFields({
  form,
  onChange,
}: {
  form: EmployeeForm;
  onChange: (next: EmployeeForm) => void;
}) {
  const set =
    (key: keyof EmployeeForm) =>
    (e: React.ChangeEvent<HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement>) =>
      onChange({ ...form, [key]: e.target.value });

  // The Sri Lankan EPF number only for a Sri Lankan company; identification for everyone (D87).
  const lk = region().country !== 'US';
  const idTypes = idTypesFor(form.country);
  // A country that does not offer the chosen ID type switches it to its first choice.
  const setCountry = (e: React.ChangeEvent<HTMLSelectElement>) => {
    const country = e.target.value;
    const types = idTypesFor(country);
    const idType = form.idType && types.includes(form.idType as IdType) ? form.idType : types[0];
    onChange({ ...form, country, idType });
  };
  const numberLabel = form.idType ? `${ID_TYPE_LABEL[form.idType as IdType]} number` : 'ID number';
  return (
    <>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Employee ID *</span>
        <input required placeholder="e.g. E-042" value={form.employeeId} onChange={set('employeeId')} />
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Full name *</span>
        <input required placeholder="Full name" value={form.name} onChange={set('name')} />
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Job title</span>
        <input placeholder="Job title" value={form.jobTitle} onChange={set('jobTitle')} />
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Department</span>
        <input placeholder="Department" value={form.department} onChange={set('department')} />
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Email</span>
        <input type="email" placeholder="Email" value={form.email} onChange={set('email')} />
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Phone</span>
        <input placeholder="Phone" value={form.phone} onChange={set('phone')} />
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Join date</span>
        <input type="date" value={form.joinDate} onChange={set('joinDate')} />
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Status</span>
        <select value={form.status} onChange={set('status')}>
          {(Object.keys(STATUS_LABEL) as EmployeeStatus[]).map((s) => (
            <option key={s} value={s}>{STATUS_LABEL[s]}</option>
          ))}
        </select>
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Employment type</span>
        <select value={form.employmentType} onChange={set('employmentType')}>
          {(Object.keys(EMPLOYMENT_TYPE_LABEL) as EmploymentType[]).map((t) => (
            <option key={t} value={t}>{!lk && t === 'CONTRACT' ? 'Contractor (not on payroll)' : EMPLOYMENT_TYPE_LABEL[t]}</option>
          ))}
        </select>
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Resigned date</span>
        <input type="date" value={form.resignedDate} onChange={set('resignedDate')} />
      </label>
      {lk && (
        <label className="block">
          <span className="text-xs font-medium text-gray-500">EPF member no.</span>
          <input placeholder="e.g. 96" value={form.epfNumber} onChange={set('epfNumber')} />
        </label>
      )}
      <label className="block">
        <span className="text-xs font-medium text-gray-500">Country</span>
        <select value={form.country} onChange={setCountry} aria-label="Country">
          <option value="">Choose a country</option>
          {COUNTRIES.map((c) => <option key={c.code} value={c.code}>{c.name}</option>)}
        </select>
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">ID type</span>
        <select value={form.idType} onChange={set('idType')} aria-label="ID type">
          <option value="">Choose</option>
          {idTypes.map((t) => <option key={t} value={t}>{ID_TYPE_LABEL[t]}</option>)}
        </select>
      </label>
      <label className="block">
        <span className="text-xs font-medium text-gray-500">{numberLabel}</span>
        <input placeholder={numberLabel} value={form.nationalId} onChange={set('nationalId')} aria-label={numberLabel} />
      </label>
      <label className="block" style={{ gridColumn: '1 / -1' }}>
        <span className="text-xs font-medium text-gray-500">Notes</span>
        <textarea rows={2} placeholder="Anything worth remembering" value={form.notes} onChange={set('notes')} />
      </label>
    </>
  );
}
