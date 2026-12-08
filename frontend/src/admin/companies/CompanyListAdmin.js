import React, { useState, useEffect, useMemo } from "react";
import { Building2, Plus } from 'lucide-react';
import { Link } from "react-router-dom";
import useSWR from "swr";
import { useTranslation } from "react-i18next";
import { useToast } from "../../components/ToastProvider";
import GlassSearchBar from "../../components/GlassSearchBar";
import GlassPageHeader from "../../components/GlassPageHeader";
import GlassConfirmModal from "../../components/GlassConfirmModal";
import CompanyListContent from "./components/CompanyListContent";
import api from "../../services/api";

const fetcher = (url) => api.get(url).then((res) => (Array.isArray(res.data) ? res.data : []));

export default function CompanyListAdmin() {
  const { t } = useTranslation();
  const toast = useToast();
  const [searchQuery, setSearchQuery] = useState("");

  const sortOptions = [
    { key: "name", label: t("companies.name", "Nombre de Empresa") },
    { key: "id", label: t("companies.id", "Identificador (#)") },
    { key: "description", label: t("companies.description", "Descripción") },
  ];

  const { data: companies = [], isLoading, mutate } = useSWR("/companies", fetcher, {
    revalidateOnFocus: false,
    dedupingInterval: 10000,
  });

  const [currentPage, setCurrentPage] = useState(1);
  const [pageSize, setPageSize] = useState(10);
  const [sortConfig, setSortConfig] = useState({ key: "name", direction: "asc" });

  const handleSort = (key) => {
    setSortConfig((prev) => {
      if (prev?.key === key) {
        return { key, direction: prev.direction === "asc" ? "desc" : "asc" };
      }
      return { key, direction: "asc" };
    });
  };

  const [deleteModalOpen, setDeleteModalOpen] = useState(false);
  const [companyToDelete, setCompanyToDelete] = useState(null);
  const [deleting, setDeleting] = useState(false);

  const confirmDelete = (company) => {
    setCompanyToDelete(company);
    setDeleteModalOpen(true);
  };

  const handleDelete = async () => {
    if (!companyToDelete) return;
    setDeleting(true);
    try {
      await api.delete(`/companies/${companyToDelete.id}`);
      toast.success(t("companies.deletedSuccess", "Empresa eliminada correctamente."));
      await mutate((prev) => (prev ? prev.filter((c) => c.id !== companyToDelete.id) : []), false);
      setDeleteModalOpen(false);
    } catch (err) {
      console.error("Error deleting company", err);
      toast.error(t("companies.deleteError", "No se pudo eliminar la empresa."));
      await mutate();
    } finally {
      setDeleting(false);
      setCompanyToDelete(null);
    }
  };

  const filteredCompanies = useMemo(() => {
    if (!searchQuery.trim()) return companies;
    const q = searchQuery.toLowerCase().trim();
    return companies.filter((c) =>
      c?.name?.toLowerCase()?.includes(q) || c?.description?.toLowerCase()?.includes(q)
    );
  }, [companies, searchQuery]);

  const sortedCompanies = useMemo(() => {
    const list = [...filteredCompanies];
    if (!sortConfig?.key) return list;

    const { key, direction } = sortConfig;
    const multiplier = direction === "asc" ? 1 : -1;

    list.sort((a, b) => {
      if (key === "id") {
        return multiplier * ((Number(a.id) || 0) - (Number(b.id) || 0));
      }
      if (key === "name") {
        return multiplier * (a.name || "").localeCompare(b.name || "", undefined, { sensitivity: "base" });
      }
      if (key === "description") {
        const descA = a.description || a.address || "";
        const descB = b.description || b.address || "";
        return multiplier * descA.localeCompare(descB, undefined, { sensitivity: "base" });
      }
      return 0;
    });

    return list;
  }, [filteredCompanies, sortConfig]);

  useEffect(() => {
    setCurrentPage(1);
  }, [searchQuery, pageSize]);

  const paginatedCompanies = useMemo(() => {
    const start = (currentPage - 1) * pageSize;
    return sortedCompanies.slice(start, start + pageSize);
  }, [sortedCompanies, currentPage, pageSize]);

  return (
    <div className="da-container">
      <div className="da-card">
        <GlassPageHeader
          icon={Building2}
          title={t("companies.title", "Gestión de Empresas")}
          subtitle={t("companies.subtitle", "Administra las entidades y empresas registradas en la plataforma")}
          actions={
            <Link className="da-btn-primary flex items-center justify-center gap-2 w-full sm:w-auto shadow-md text-decoration-none" to="/companies/new">
              <Plus size="1em" aria-hidden="true" /> {t("companies.create", "Nueva Empresa")}
            </Link>
          }
        />

        <div className="mb-4">
          <GlassSearchBar
            placeholder={t("companies.searchPlaceholder", "Buscar empresa por nombre o descripción...")}
            onSearch={(q) => setSearchQuery(q)}
          />
        </div>

        <CompanyListContent
          isLoading={isLoading}
          companiesCount={companies.length}
          filteredCount={filteredCompanies.length}
          paginatedCompanies={paginatedCompanies}
          sortOptions={sortOptions}
          sortConfig={sortConfig}
          onSort={handleSort}
          currentPage={currentPage}
          pageSize={pageSize}
          onPageChange={setCurrentPage}
          onPageSizeChange={setPageSize}
          onConfirmDelete={confirmDelete}
          t={t}
        />
      </div>

      <GlassConfirmModal
        isOpen={deleteModalOpen}
        toggle={() => setDeleteModalOpen(!deleteModalOpen)}
        title={t("companies.deleteModalTitle", "Eliminar Empresa")}
        message={
          <p className="mb-0">
            {t("companies.deleteModalPrompt", "¿Estás seguro de que deseas eliminar la empresa")}{" "}
            <strong className="text-slate-900 dark:text-white">"{companyToDelete?.name}"</strong>?
          </p>
        }
        warningMessage={t("companies.deleteModalWarning", "Los usuarios asignados a esta empresa quedarán desasociados de forma segura sin perder su cuenta.")}
        confirmVariant="danger"
        confirmText={t("common.delete", "Eliminar")}
        loading={deleting}
        onConfirm={handleDelete}
      />
    </div>
  );
}
