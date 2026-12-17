import { invoke } from "@tauri-apps/api/core";
import { screen } from "@testing-library/react";
import userEvent from "@testing-library/user-event";
import { renderWithTheme as render } from "../../../test/renderWithTheme";
import { expect, it, vi } from "vitest";
import { CommandCodeSelect } from "../CommandCodeSelect";
import { CommandCodeCatalogRevision } from "../commandCodeCatalogRevision";

it("identifies an empty rule slot on focus and opens the picker from the keyboard", async () => {
  const user = userEvent.setup();
  render(<CommandCodeSelect compact onChange={vi.fn()} />);
  const trigger = screen.getByRole("button", { name: "选择纹章" });
  await user.tab();
  expect(trigger).toHaveFocus();
  expect(await screen.findByRole("tooltip")).toHaveTextContent("选择纹章");
  await user.keyboard("{Enter}");
  expect(screen.getByRole("dialog", { name: "选择纹章" })).toBeVisible();
  await user.keyboard("{Escape}");
  expect(screen.queryByRole("dialog")).toBeNull();
  expect(trigger).toHaveFocus();
});

it("shows the selected code name on a compact trigger even without artwork", async () => {
  vi.mocked(invoke).mockResolvedValue({ status: "ready", entries: [
    { id: 101, collectionNo: 1, name: "纹章：人类" },
  ] });
  const user = userEvent.setup();
  render(<CommandCodeSelect compact value={101} onChange={vi.fn()} />);
  const trigger = await screen.findByRole("button", { name: "更换纹章，纹章：人类" });
  await user.hover(trigger);
  expect(await screen.findByRole("tooltip")).toHaveTextContent("纹章：人类");
});

it("refreshes regional names and retains the saved id when the catalog is unavailable", async () => {
  const mock = vi.mocked(invoke);
  const onChange = vi.fn();
  const select = (revision: string) => <CommandCodeCatalogRevision.Provider value={revision}>
    <CommandCodeSelect value={101} onChange={onChange} />
  </CommandCodeCatalogRevision.Provider>;
  mock.mockResolvedValueOnce({ status: "ready", entries: [{ id: 101, name: "日服名称" }] });
  const view = render(select("jp/1"));
  expect(await screen.findByRole("button", { name: "更换纹章，日服名称" })).toBeVisible();
  mock.mockResolvedValueOnce({ status: "ready", entries: [{ id: 101, name: "国服名称" }] });
  view.rerender(select("cn/1"));
  expect(await screen.findByRole("button", { name: "更换纹章，国服名称" })).toBeVisible();
  mock.mockRejectedValue(new Error("unavailable"));
  view.rerender(select("cn/2"));
  await userEvent.setup().click(await screen.findByRole("button", { name: "更换纹章，#101" }));
  expect(await screen.findByText("纹章目录不可用")).toBeVisible();

  expect(onChange).not.toHaveBeenCalled();
});

it("searches by number and name, shows the icon, and selects the matching entry", async () => {
  vi.mocked(invoke).mockResolvedValue({ status: "ready", entries: [
    { id: 101, collectionNo: 12, name: "第一位从者", iconPath: "/icons/101.png" },
    { id: 102, collectionNo: 31, name: "人理的纹章", iconPath: "/icons/102.png" },
  ] });
  const user = userEvent.setup();
  const onChange = vi.fn();
  const { container } = render(<CommandCodeSelect onChange={onChange} />);
  expect(container).toHaveTextContent(/^选择纹章$/);
  await user.click(screen.getByRole("button", { name: "选择纹章" }));
  const search = screen.getByRole("textbox", { name: "搜索纹章" });
  await user.type(search, "012");
  expect(screen.getByRole("button", { name: /第一位从者/ }).querySelector("img")).toHaveAttribute("src", expect.stringContaining("/icons/101.png"));
  expect(screen.queryByRole("button", { name: /人理/ })).toBeNull();
  await user.clear(search);
  await user.type(search, "人理");
  await user.click(screen.getByRole("button", { name: /人理的纹章/ }));
  expect(onChange).toHaveBeenCalledWith(102);
  expect(screen.queryByRole("dialog")).toBeNull();
});

it("filters by collection number and only matches complete internal IDs", async () => {
  vi.mocked(invoke).mockResolvedValue({ status: "ready", entries: [
    { id: 8400120, collectionNo: 14, name: "第一位从者" },
    { id: 8400400, collectionNo: 40, name: "尚青幻想的令印" },
    { id: 8400840, collectionNo: 84, name: "鞍马的天才" },
    { id: 8401230, collectionNo: 120, name: "日轮的画笔" },
  ] });
  const user = userEvent.setup();
  render(<CommandCodeSelect onChange={vi.fn()} />);
  await user.click(screen.getByRole("button", { name: "选择纹章" }));
  const search = screen.getByRole("textbox", { name: "搜索纹章" });
  for (const [query, expected] of [["84", 84], ["40", 40], ["120", 120], ["8400120", 14]] as const) {
    await user.clear(search);
    await user.type(search, query);
    expect(screen.getAllByText(/^No\./).map(item => item.textContent)).toEqual([`No.${expected}`]);
  }
});

it("recovers a saved selection when reopening after a catalog failure", async () => {
  const mock = vi.mocked(invoke);
  mock.mockRejectedValue(new Error("unavailable"));
  const user = userEvent.setup();
  const onChange = vi.fn();
  render(<CommandCodeSelect value={101} onChange={onChange} />);
  await user.click(screen.getByRole("button", { name: "更换纹章，#101" }));
  expect(await screen.findByText("纹章目录不可用")).toBeVisible();
  await user.click(screen.getByRole("button", { name: "关闭" }));
  mock.mockResolvedValue({ status: "ready", entries: [
    { id: 101, collectionNo: 12, name: "原纹章" },
    { id: 102, collectionNo: 31, name: "新纹章" },
  ] });
  await user.click(screen.getByRole("button", { name: "更换纹章，#101" }));
  expect(await screen.findByRole("button", { name: /原纹章/, pressed: true })).toBeVisible();
  expect(onChange).not.toHaveBeenCalled();
  await user.type(screen.getByRole("textbox", { name: "搜索纹章" }), "031");
  await user.click(screen.getByRole("button", { name: /新纹章/ }));
  expect(onChange).toHaveBeenCalledWith(102);
});
