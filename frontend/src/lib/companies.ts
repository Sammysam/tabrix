import api from '../api/client';
import { clearAssistantChat } from './assistant';

/** D95: a company the signed-in person works in. */
export interface Company {
  id: string;
  name: string;
  /** The company this window has open. */
  current: boolean;
}

export async function listCompanies(): Promise<Company[]> {
  const { data } = await api.get<Company[]>('/companies');
  return data;
}

/**
 * Opens another company: a sign-in for it (no password again), then the whole app reloads so
 * nothing of the previous company's screens stays on show.
 */
export async function openCompany(id: string, to = '/'): Promise<void> {
  const { data } = await api.post<{ accessToken: string }>(`/companies/${encodeURIComponent(id)}/open`);
  localStorage.setItem('accessToken', data.accessToken);
  clearAssistantChat();
  window.location.assign(to);
}

/** Adds a company (Administrators) and opens its setup wizard. */
export async function addCompany(name: string): Promise<void> {
  const { data } = await api.post<{ accessToken: string }>('/companies', { name });
  localStorage.setItem('accessToken', data.accessToken);
  clearAssistantChat();
  window.location.assign('/company-setup');
}

/** Where to go after signing in: the choice of company first when there is more than one. */
export async function landingAfterSignIn(): Promise<string> {
  try {
    return (await listCompanies()).length > 1 ? '/choose-company' : '/';
  } catch {
    return '/';
  }
}
