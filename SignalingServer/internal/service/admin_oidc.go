package service

import (
	"context"
	"errors"
	"fmt"

	"quickdesk/signaling/internal/models"

	"gorm.io/gorm"
)

// KURUM: Keycloak accounts of the admin console.

const maxAdminNameRunes = 40 // leaves room for a " (12)" suffix in 50 chars

// LoginByOIDC returns the console account tied to a Keycloak subject, creating
// it on first sign-in. The role always follows the Keycloak group. Accounts are
// matched by subject only, never by name.
func (s *AdminUserService) LoginByOIDC(ctx context.Context, id *OIDCIdentity) (*models.AdminUser, error) {
	if id.Role == "" {
		return nil, ErrOIDCNotAllowed
	}
	find := func() (*models.AdminUser, error) {
		u, err := s.repo.GetByOIDCSubject(ctx, id.Subject)
		if err != nil {
			return nil, err
		}
		if !u.Status {
			return nil, ErrAccountDisabled
		}
		if err := s.SyncSSORole(ctx, u, id.Role); err != nil {
			return nil, err
		}
		return u, nil
	}
	u, err := find()
	if !errors.Is(err, gorm.ErrRecordNotFound) {
		return u, err
	}

	name := []rune(id.Name)
	if len(name) < 3 {
		name = []rune("Keycloak kullanıcısı")
	}
	if len(name) > maxAdminNameRunes {
		name = name[:maxAdminNameRunes]
	}
	subject := id.Subject
	for n := 1; n <= 50; n++ {
		candidate := string(name)
		if n > 1 {
			candidate = fmt.Sprintf("%s (%d)", candidate, n)
		}
		_, err := s.repo.GetByUsername(ctx, candidate)
		if err == nil {
			continue
		}
		if !errors.Is(err, gorm.ErrRecordNotFound) {
			return nil, err
		}
		// The empty password never matches a bcrypt hash and local sign-in is
		// refused for these accounts anyway.
		created := &models.AdminUser{Username: candidate, OIDCSubject: &subject, Role: id.Role, Status: true}
		if err := s.repo.Create(ctx, created); err == nil {
			return created, nil
		}
		// Lost a race for the name or for this same person's first sign-in.
		if existing, err := find(); !errors.Is(err, gorm.ErrRecordNotFound) {
			return existing, err
		}
	}
	return nil, ErrAdminConflict
}

// SyncSSORole applies the role Keycloak reports. Permissions are read from the
// database on every request, so a change takes effect immediately.
func (s *AdminUserService) SyncSSORole(ctx context.Context, u *models.AdminUser, role string) error {
	if u.Role == role {
		return nil
	}
	if err := s.repo.SetSSORole(ctx, u.ID, role); err != nil {
		return err
	}
	fresh, err := s.repo.GetByID(ctx, u.ID)
	if err != nil {
		return err
	}
	*u = *fresh
	return nil
}
