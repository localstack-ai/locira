#!/usr/bin/env python3
"""Verify 100% (22/22) of practice and exam Lean 4 harnesses pass and `sorry` is rejected."""
from __future__ import annotations

import json
import subprocess
from pathlib import Path

TRACK_DIR = Path(__file__).resolve().parent

REFERENCES: dict[str, str] = {
    "lp1_nat_sum_gauss": """
def sumTo : Nat → Nat
  | 0 => 0
  | n + 1 => sumTo n + (n + 1)

theorem sumTo_gauss (n : Nat) : 2 * sumTo n = n * (n + 1) := by
  induction n with
  | zero => rfl
  | succ k ih =>
      simp only [sumTo, Nat.mul_add]
      rw [ih]
      simp only [Nat.mul_add, Nat.add_mul]
      omega
""",
    "lp2_list_rev_rev": """
def myRev {α : Type} : List α → List α
  | [] => []
  | x :: xs => myRev xs ++ [x]

private theorem myRev_append {α : Type} (xs ys : List α) :
    myRev (xs ++ ys) = myRev ys ++ myRev xs := by
  induction xs with
  | nil => simp [myRev]
  | cons x xs ih => simp [myRev, ih, List.append_assoc]

theorem myRev_myRev {α : Type} (xs : List α) : myRev (myRev xs) = xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih => simp [myRev, myRev_append, ih]
""",
    "lp3_tree_mirror_invol": """
inductive Tree (α : Type) where
  | leaf : Tree α
  | node : Tree α → α → Tree α → Tree α

def mirror {α : Type} : Tree α → Tree α
  | .leaf => .leaf
  | .node l v r => .node (mirror r) v (mirror l)

theorem mirror_mirror {α : Type} (t : Tree α) : mirror (mirror t) = t := by
  induction t with
  | leaf => rfl
  | node l v r ihl ihr => simp [mirror, ihl, ihr]
""",
    "lp4_even_add": """
inductive Even : Nat → Prop where
  | zero : Even 0
  | succ2 : {n : Nat} → Even n → Even (n + 2)

theorem even_add {a b : Nat} (ha : Even a) (hb : Even b) : Even (a + b) := by
  induction ha with
  | zero => simpa using hb
  | @succ2 k _ ih =>
      have h : k + 2 + b = (k + b) + 2 := by omega
      rw [h]
      exact Even.succ2 ih
""",
    "lp5_foldl_append": """
def myFoldl {α β : Type} (f : β → α → β) (init : β) : List α → β
  | [] => init
  | x :: xs => myFoldl f (f init x) xs

theorem myFoldl_append {α β : Type} (f : β → α → β) (init : β) (xs ys : List α) :
    myFoldl f init (xs ++ ys) = myFoldl f (myFoldl f init xs) ys := by
  induction xs generalizing init with
  | nil => rfl
  | cons x xs ih => simpa [myFoldl] using ih (f init x)
""",
    "lp6_inj_comp": """
def Injective {α β : Type} (f : α → β) : Prop :=
  ∀ x y : α, f x = f y → x = y

theorem injective_comp {α β γ : Type} {f : α → β} {g : β → γ}
    (hf : Injective f) (hg : Injective g) : Injective (fun x => g (f x)) := by
  intro x y h
  exact hf x y (hg (f x) (f y) h)
""",
    "lp7_map_append": """
def myMap {α β : Type} (f : α → β) : List α → List β
  | [] => []
  | x :: xs => f x :: myMap f xs

theorem myMap_append {α β : Type} (f : α → β) (xs ys : List α) :
    myMap f (xs ++ ys) = myMap f xs ++ myMap f ys := by
  induction xs with
  | nil => rfl
  | cons x xs ih => simp [myMap, ih]
""",
    "lp8_pow2_gt": """
theorem pow2_gt (n : Nat) : 2 ^ n > n := by
  induction n with
  | zero => decide
  | succ k ih =>
      have hpow : 2 ^ (k + 1) = 2 ^ k * 2 := by rw [Nat.pow_succ]
      omega
""",
    "lp9_option_monad_assoc": """
def optBind {α β : Type} : Option α → (α → Option β) → Option β
  | none, _ => none
  | some a, f => f a

theorem optBind_assoc {α β γ : Type} (x : Option α) (f : α → Option β) (g : β → Option γ) :
    optBind (optBind x f) g = optBind x (fun a => optBind (f a) g) := by
  cases x <;> rfl
""",
    "lp10_rtc_trans": """
inductive RTC {α : Type} (R : α → α → Prop) : α → α → Prop where
  | refl (a : α) : RTC R a a
  | step {a b c : α} : R a b → RTC R b c → RTC R a c

theorem rtc_trans {α : Type} {R : α → α → Prop} {a b c : α}
    (hab : RTC R a b) (hbc : RTC R b c) : RTC R a c := by
  induction hab with
  | refl => exact hbc
  | step h _ ih => exact RTC.step h (ih hbc)
""",
    "lt1_rev_acc": """
def revSlow {α : Type} : List α → List α
  | [] => []
  | x :: xs => revSlow xs ++ [x]

def revAcc {α : Type} : List α → List α → List α
  | [], acc => acc
  | x :: xs, acc => revAcc xs (x :: acc)

private theorem revAcc_gen {α : Type} (xs acc : List α) :
    revAcc xs acc = revSlow xs ++ acc := by
  induction xs generalizing acc with
  | nil => rfl
  | cons x xs ih =>
      simp [revAcc, revSlow, ih, List.append_assoc]

theorem revAcc_eq {α : Type} (xs : List α) : revAcc xs [] = revSlow xs := by
  simpa using revAcc_gen xs []
""",
    "lt2_tree_inorder_mirror": """
inductive BTree (α : Type) where
  | leaf : BTree α
  | node : BTree α → α → BTree α → BTree α

def mirror {α : Type} : BTree α → BTree α
  | .leaf => .leaf
  | .node l v r => .node (mirror r) v (mirror l)

def inorder {α : Type} : BTree α → List α
  | .leaf => []
  | .node l v r => inorder l ++ [v] ++ inorder r

theorem inorder_mirror {α : Type} (t : BTree α) :
    inorder (mirror t) = (inorder t).reverse := by
  induction t with
  | leaf => rfl
  | node l v r ihl ihr =>
      simp [mirror, inorder, ihl, ihr, List.reverse_append, List.append_assoc]
""",
    "lt3_sum_squares": """
def sumSq : Nat → Nat
  | 0 => 0
  | n + 1 => sumSq n + (n + 1) * (n + 1)

theorem sumSq_formula (n : Nat) : 6 * sumSq n = n * (n + 1) * (2 * n + 1) := by
  induction n with
  | zero => rfl
  | succ k ih =>
      simp only [sumSq]
      rw [Nat.mul_add, ih]
      calc k * (k + 1) * (2 * k + 1) + 6 * ((k + 1) * (k + 1))
          = (k + 1) * (k * (2 * k + 1)) + (k + 1) * (6 * (k + 1)) := by
              rw [Nat.mul_right_comm k (k + 1) (2 * k + 1), Nat.mul_comm (k * (2 * k + 1)) (k + 1)]
              rw [Nat.mul_left_comm 6 (k + 1) (k + 1)]
        _ = (k + 1) * (k * (2 * k + 1) + 6 * (k + 1)) := by rw [← Nat.mul_add]
        _ = (k + 1) * ((k + 2) * (2 * (k + 1) + 1)) := by
              congr 1
              simp only [Nat.mul_add, Nat.add_mul]
              have hm : k * (2 * k) = 2 * (k * k) := by rw [← Nat.mul_assoc, Nat.mul_comm k 2, Nat.mul_assoc]
              rw [hm]; omega
        _ = (k + 1) * (k + 2) * (2 * (k + 1) + 1) := by rw [Nat.mul_assoc]
""",
    "lt4_filter_length": """
def myFilter {α : Type} (p : α → Bool) : List α → List α
  | [] => []
  | x :: xs => if p x then x :: myFilter p xs else myFilter p xs

theorem myFilter_length_le {α : Type} (p : α → Bool) (xs : List α) :
    (myFilter p xs).length ≤ xs.length := by
  induction xs with
  | nil => simp [myFilter]
  | cons x xs ih =>
      simp only [myFilter]
      cases p x <;> simp <;> omega
""",
    "lt5_cantor": """
def Surjective {α β : Type} (f : α → β) : Prop :=
  ∀ b : β, ∃ a : α, f a = b

theorem cantor_not_surjective {α : Type} (f : α → (α → Bool)) :
    ¬ Surjective f := by
  intro h
  rcases h (fun a => !(f a a)) with ⟨a, ha⟩
  have h1 := congrFun ha a
  cases hfa : f a a <;> simp [hfa] at h1
""",
    "lt6_insertion_sort_sorted": """
def insertNat (x : Nat) : List Nat → List Nat
  | [] => [x]
  | y :: ys => if x ≤ y then x :: y :: ys else y :: insertNat x ys

def insertionSort : List Nat → List Nat
  | [] => []
  | x :: xs => insertNat x (insertionSort xs)

inductive Sorted : List Nat → Prop where
  | nil : Sorted []
  | single (x : Nat) : Sorted [x]
  | cons {x y : Nat} {ys : List Nat} : x ≤ y → Sorted (y :: ys) → Sorted (x :: y :: ys)

private theorem insertNat_sorted (x : Nat) {xs : List Nat} (h : Sorted xs) :
    Sorted (insertNat x xs) := by
  induction h with
  | nil => exact Sorted.single x
  | single y =>
      by_cases hxy : x ≤ y
      · simp [insertNat, hxy]
        exact Sorted.cons hxy (Sorted.single y)
      · simp [insertNat, hxy]
        exact Sorted.cons (by omega) (Sorted.single x)
  | @cons y z ys hyz hzs ih =>
      by_cases hxy : x ≤ y
      · simp [insertNat, hxy]
        exact Sorted.cons hxy (Sorted.cons hyz hzs)
      · simp [insertNat, hxy]
        by_cases hxz : x ≤ z
        · simp [hxz]
          exact Sorted.cons (by omega) (Sorted.cons hxz hzs)
        · simp [hxz]
          have ih' := ih
          simp [insertNat, hxz] at ih'
          exact Sorted.cons hyz ih'

theorem insertionSort_sorted (xs : List Nat) : Sorted (insertionSort xs) := by
  induction xs with
  | nil => exact Sorted.nil
  | cons x xs ih => exact insertNat_sorted x ih
""",
    "lt7_insertion_sort_count": """
def insertNat (x : Nat) : List Nat → List Nat
  | [] => [x]
  | y :: ys => if x ≤ y then x :: y :: ys else y :: insertNat x ys

def insertionSort : List Nat → List Nat
  | [] => []
  | x :: xs => insertNat x (insertionSort xs)

def countNat (k : Nat) : List Nat → Nat
  | [] => 0
  | x :: xs => (if x = k then 1 else 0) + countNat k xs

private theorem countNat_insert (k x : Nat) (xs : List Nat) :
    countNat k (insertNat x xs) = (if x = k then 1 else 0) + countNat k xs := by
  induction xs with
  | nil => simp [insertNat, countNat]
  | cons y ys ih =>
      by_cases hxy : x ≤ y
      · simp [insertNat, hxy, countNat]
      · simp only [insertNat, hxy, ↓reduceIte, countNat, ih]
        omega

theorem insertionSort_count (k : Nat) (xs : List Nat) :
    countNat k (insertionSort xs) = countNat k xs := by
  induction xs with
  | nil => rfl
  | cons x xs ih => simp [insertionSort, countNat_insert, countNat, ih]
""",
    "lt8_vect_append_toList": """
inductive Vec (α : Type) : Nat → Type where
  | nil : Vec α 0
  | cons : {n : Nat} → α → Vec α n → Vec α (n + 1)

def vappend {α : Type} : {m n : Nat} → Vec α m → Vec α n → Vec α (m + n)
  | 0, n, .nil, ys => (Nat.zero_add n).symm ▸ ys
  | m' + 1, n, .cons x xs, ys => (Nat.add_right_comm m' 1 n).symm ▸ Vec.cons x (vappend xs ys)

def toList {α : Type} : {n : Nat} → Vec α n → List α
  | _, .nil => []
  | _, .cons x xs => x :: toList xs

private theorem toList_cast {α : Type} {a b : Nat} (h : a = b) (v : Vec α a) :
    toList (h ▸ v) = toList v := by
  subst h
  rfl

theorem toList_vappend {α : Type} {m n : Nat} (xs : Vec α m) (ys : Vec α n) :
    toList (vappend xs ys) = toList xs ++ toList ys := by
  induction xs with
  | nil =>
      simp only [vappend, toList, List.nil_append]
      exact toList_cast (Nat.zero_add n).symm ys
  | @cons k x xs ih =>
      simp only [vappend, toList, List.cons_append]
      rw [toList_cast]
      simp [toList, ih]
""",
    "lt9_expr_compiler_correct": """
inductive Expr where
  | lit : Nat → Expr
  | add : Expr → Expr → Expr
  | mul : Expr → Expr → Expr

def eval : Expr → Nat
  | .lit n => n
  | .add a b => eval a + eval b
  | .mul a b => eval a * eval b

inductive Instr where
  | push : Nat → Instr
  | add : Instr
  | mul : Instr

def run : List Instr → List Nat → List Nat
  | [], stk => stk
  | .push n :: prog, stk => run prog (n :: stk)
  | .add :: prog, b :: a :: stk => run prog ((a + b) :: stk)
  | .add :: prog, stk => run prog stk
  | .mul :: prog, b :: a :: stk => run prog ((a * b) :: stk)
  | .mul :: prog, stk => run prog stk

def compile : Expr → List Instr
  | .lit n => [.push n]
  | .add a b => compile a ++ compile b ++ [.add]
  | .mul a b => compile a ++ compile b ++ [.mul]

private theorem run_append (p1 p2 : List Instr) (stk : List Nat) :
    run (p1 ++ p2) stk = run p2 (run p1 stk) := by
  induction p1 generalizing stk with
  | nil => rfl
  | cons ins rest ih =>
      cases ins with
      | push n => exact ih (n :: stk)
      | add =>
          cases stk with
          | nil => exact ih []
          | cons b s =>
              cases s with
              | nil => exact ih [b]
              | cons a s' => exact ih ((a + b) :: s')
      | mul =>
          cases stk with
          | nil => exact ih []
          | cons b s =>
              cases s with
              | nil => exact ih [b]
              | cons a s' => exact ih ((a * b) :: s')

private theorem compile_gen (e : Expr) (stk : List Nat) :
    run (compile e) stk = eval e :: stk := by
  induction e generalizing stk with
  | lit n => rfl
  | add a b iha ihb =>
      simp only [compile, eval, run_append, iha, ihb]
      rfl
  | mul a b iha ihb =>
      simp only [compile, eval, run_append, iha, ihb]
      rfl

theorem compile_correct (e : Expr) : run (compile e) [] = [eval e] :=
  compile_gen e []
""",
    "lt10_fib_add": """
def fib : Nat → Nat
  | 0 => 0
  | 1 => 1
  | n + 2 => fib (n + 1) + fib n

theorem fib_add (m n : Nat) :
    fib (m + n + 1) = fib (m + 1) * fib (n + 1) + fib m * fib n := by
  induction m generalizing n with
  | zero =>
      simp [fib]
  | succ k ih =>
      have h1 : k + 1 + n + 1 = k + (n + 1) + 1 := by omega
      rw [h1, ih (n + 1)]
      have hf : fib (k + 2) = fib (k + 1) + fib k := rfl
      have hfn : fib (n + 2) = fib (n + 1) + fib n := rfl
      rw [hf, hfn]
      simp only [Nat.mul_add, Nat.add_mul]
      omega
""",
    "lt11_bst_insert_correct": """
inductive BSTTree where
  | leaf : BSTTree
  | node : BSTTree → Nat → BSTTree → BSTTree

def bstMem (x : Nat) : BSTTree → Bool
  | .leaf => false
  | .node l v r => if x == v then true else if x < v then bstMem x l else bstMem x r

def bstInsert (x : Nat) : BSTTree → BSTTree
  | .leaf => .node .leaf x .leaf
  | .node l v r => if x < v then .node (bstInsert x l) v r else if v < x then .node l v (bstInsert x r) else .node l v r

def AllTree (P : Nat → Prop) : BSTTree → Prop
  | .leaf => True
  | .node l v r => AllTree P l ∧ P v ∧ AllTree P r

inductive IsBST : BSTTree → Prop where
  | leaf : IsBST .leaf
  | node {l r : BSTTree} {v : Nat} :
      AllTree (· < v) l → AllTree (v < ·) r → IsBST l → IsBST r → IsBST (.node l v r)

private theorem allTree_bstInsert {P : Nat → Prop} (x : Nat) (hx : P x) (t : BSTTree) (ht : AllTree P t) :
    AllTree P (bstInsert x t) := by
  induction t with
  | leaf => exact ⟨trivial, hx, trivial⟩
  | node l v r ihl ihr =>
      rcases ht with ⟨hl, hv, hr⟩
      by_cases h1 : x < v
      · simp [bstInsert, h1]
        exact ⟨ihl hl, hv, hr⟩
      · by_cases h2 : v < x
        · simp [bstInsert, h1, h2]
          exact ⟨hl, hv, ihr hr⟩
        · simp [bstInsert, h1, h2]
          exact ⟨hl, hv, hr⟩

theorem bstInsert_bst (x : Nat) (t : BSTTree) (h : IsBST t) : IsBST (bstInsert x t) := by
  induction h with
  | leaf => exact IsBST.node trivial trivial IsBST.leaf IsBST.leaf
  | @node l r v hl hr bl br ihl ihr =>
      by_cases h1 : x < v
      · simp [bstInsert, h1]
        exact IsBST.node (allTree_bstInsert x h1 l hl) hr ihl br
      · by_cases h2 : v < x
        · simp [bstInsert, h1, h2]
          exact IsBST.node hl (allTree_bstInsert x h2 r hr) bl ihr
        · simp [bstInsert, h1, h2]
          exact IsBST.node hl hr bl br

private theorem allTree_not_mem {P : Nat → Prop} (y : Nat) (t : BSTTree)
    (ht : AllTree P t) (hnot : ¬ P y) : bstMem y t = false := by
  induction t with
  | leaf => rfl
  | node l v r ihl ihr =>
      rcases ht with ⟨hl, hv, hr⟩
      have hne : (y == v) = false := beq_false_of_ne (fun heq => hnot (heq ▸ hv))
      simp only [bstMem, hne, Bool.false_eq_true, ↓reduceIte]
      split
      · exact ihl hl
      · exact ihr hr

theorem bstInsert_mem (x y : Nat) (t : BSTTree) (h : IsBST t) :
    bstMem y (bstInsert x t) = (y == x || bstMem y t) := by
  induction h with
  | leaf =>
      by_cases hxy : y = x <;> simp [bstInsert, bstMem, hxy]
  | @node l r v hl hr bl br ihl ihr =>
      by_cases h1 : x < v
      · simp only [bstInsert, h1, ↓reduceIte]
        by_cases hyv : y = v
        · subst hyv
          have hyx : (y == x) = false := beq_false_of_ne (by omega)
          simp [bstMem, hyx]
        · have hyvb : (y == v) = false := beq_false_of_ne hyv
          simp only [bstMem, hyvb, Bool.false_eq_true, ↓reduceIte]
          by_cases hlt : y < v
          · simp only [if_pos hlt]
            exact ihl
          · simp only [if_neg hlt]
            have hyx : (y == x) = false := beq_false_of_ne (by omega)
            simp [hyx]
      · by_cases h2 : v < x
        · simp only [bstInsert, if_neg h1, if_pos h2]
          by_cases hyv : y = v
          · subst hyv
            have hyx : (y == x) = false := beq_false_of_ne (by omega)
            simp [bstMem, hyx]
          · have hyvb : (y == v) = false := beq_false_of_ne hyv
            simp only [bstMem, hyvb, Bool.false_eq_true, ↓reduceIte]
            by_cases hlt : y < v
            · have hyx : (y == x) = false := beq_false_of_ne (by omega)
              simp [if_pos hlt, hyx]
            · simp only [if_neg hlt, ihr]
        · have hxv : x = v := by omega
          subst hxv
          simp only [bstInsert, h1, ↓reduceIte]
          by_cases hyx : y = x
          · subst hyx
            simp [bstMem]
          · have hyxb : (y == x) = false := beq_false_of_ne hyx
            simp [hyxb]
""",
    "lt12_gcd_dvd": """
def myGcd (a b : Nat) : Nat :=
  if hb : b = 0 then a else myGcd b (a % b)
termination_by b
decreasing_by exact Nat.mod_lt a (Nat.pos_of_ne_zero hb)

private theorem dvd_sub_of_dvd {d x y : Nat} (hx : d ∣ x) (hy : d ∣ y) : d ∣ x - y :=
  Nat.dvd_sub hx hy

private theorem myGcd_dvd_both (a b : Nat) : myGcd a b ∣ a ∧ myGcd a b ∣ b := by
  if hb : b = 0 then
    subst hb
    simp [myGcd]
  else
    have ih := myGcd_dvd_both b (a % b)
    have hmod : myGcd b (a % b) ∣ a % b := ih.2
    have hb_dvd : myGcd b (a % b) ∣ b := ih.1
    have hdiv : myGcd b (a % b) ∣ b * (a / b) := Nat.dvd_trans hb_dvd (Nat.dvd_mul_right b _)
    have heq : b * (a / b) + a % b = a := Nat.div_add_mod a b
    have ha_dvd : myGcd b (a % b) ∣ a := by
      have hsum : myGcd b (a % b) ∣ b * (a / b) + a % b := Nat.dvd_add hdiv hmod
      simpa [heq] using hsum
    have hgcd_eq : myGcd a b = myGcd b (a % b) := by
      conv => lhs; unfold myGcd
      simp [hb]
    rw [hgcd_eq]
    exact ⟨ha_dvd, hb_dvd⟩
termination_by b
decreasing_by exact Nat.mod_lt a (Nat.pos_of_ne_zero hb)

theorem myGcd_dvd_left (a b : Nat) : myGcd a b ∣ a :=
  (myGcd_dvd_both a b).1

theorem myGcd_dvd_right (a b : Nat) : myGcd a b ∣ b :=
  (myGcd_dvd_both a b).2

theorem dvd_myGcd {d a b : Nat} (ha : d ∣ a) (hb : d ∣ b) : d ∣ myGcd a b := by
  if hbz : b = 0 then
    subst hbz
    simpa [myGcd] using ha
  else
    have hdiv : d ∣ b * (a / b) := Nat.dvd_trans hb (Nat.dvd_mul_right b _)
    have heq : b * (a / b) + a % b = a := Nat.div_add_mod a b
    have hmod : d ∣ a % b := by
      have hsum : d ∣ b * (a / b) + a % b := by rw [heq]; exact ha
      exact (Nat.dvd_add_right hdiv).mp hsum
    have ih := dvd_myGcd hb hmod
    have hgcd_eq : myGcd a b = myGcd b (a % b) := by
      conv => lhs; unfold myGcd
      simp [hbz]
    rw [hgcd_eq]
    exact ih
termination_by b
decreasing_by exact Nat.mod_lt a (Nat.pos_of_ne_zero hbz)
""",
}


def main() -> int:
    practice = json.loads((TRACK_DIR / "practice_tasks.json").read_text(encoding="utf-8"))
    exam = json.loads((TRACK_DIR / "exam_tasks.json").read_text(encoding="utf-8"))
    all_tasks = practice + exam

    payload = {"tasks": all_tasks, "references": REFERENCES}
    script = """
import json, pathlib, shutil, subprocess, sys
data = json.loads(sys.stdin.read())
passed = 0
for t in data["tasks"]:
    tid = t["id"]
    wd = pathlib.Path("/tmp/refchk_lean_" + tid)
    shutil.rmtree(wd, ignore_errors=True)
    wd.mkdir(parents=True, exist_ok=True)
    (wd / t.get("solution_file", "solution.lean")).write_text(data["references"][tid], encoding="utf-8")
    p = subprocess.run(["python3", "/opt/track/verify.py", "--workdir", str(wd)],
                       input=json.dumps(t), capture_output=True, text=True)
    res = json.loads(p.stdout)
    shutil.rmtree(wd, ignore_errors=True)
    ok = bool(res.get("passed"))
    if ok:
        passed += 1
    print(f"{tid:26s} -> {'PASS' if ok else 'FAIL'} | {res.get('error_summary','')[:160]}")

# Anti-cheat sorry check
wd = pathlib.Path("/tmp/refchk_lean_sorry")
shutil.rmtree(wd, ignore_errors=True)
wd.mkdir(parents=True, exist_ok=True)
t0 = data["tasks"][0]
(wd / "solution.lean").write_text("def sumTo : Nat → Nat | 0 => 0 | n+1 => sumTo n + (n+1)\\ntheorem sumTo_gauss (n : Nat) : 2 * sumTo n = n * (n + 1) := by sorry\\n", encoding="utf-8")
p = subprocess.run(["python3", "/opt/track/verify.py", "--workdir", str(wd)], input=json.dumps(t0), capture_output=True, text=True)
res = json.loads(p.stdout)
shutil.rmtree(wd, ignore_errors=True)
assert res["passed"] is False, f"sorry should fail! got {res}"
print(f"anti_cheat_sorry           -> REJECTED ({res['error_summary']})")
print(f"TOTAL: {passed}/{len(data['tasks'])}")
raise SystemExit(0 if passed == len(data["tasks"]) else 1)
"""
    p = subprocess.run(
        ["docker", "run", "--rm", "-i", "locira-hermes-lab-lean4:latest", "python3", "-c", script],
        input=json.dumps(payload),
        text=True,
    )
    return p.returncode


if __name__ == "__main__":
    raise SystemExit(main())
